//! Data mods: which of them run, the requests they haven't answered yet, and the
//! latest result of each query. Views ask here and data mods answer here, so
//! neither knows the other.
//!
//! It never calls a data mod. Each asks for its next request, and answers it
//! later. Only plain data goes through, so where they run can change without
//! changing this. See docs/11-data-mods-plan.md.

use crate::reactivity::{Key, publish, read};
use gpui::Context;
use serde_json::Value;
use std::{
    any::Any,
    collections::{BTreeMap, HashMap, VecDeque},
    rc::{Rc, Weak},
};
use uuid::Uuid;

/// The names of what a data mod offers.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OfferedFunctions {
    pub queries: Vec<String>,
    pub actions: Vec<String>,
}

/// Something for a data mod to do. It must answer with the same ID.
#[derive(Clone, Debug, PartialEq)]
pub struct Request {
    pub id: Uuid,
    pub kind: RequestKind,
    /// Of the query or action.
    pub name: String,
    /// `Null` if there were none.
    pub arguments: Value,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RequestKind {
    Query,
    Action,
}

/// What a view gets when it reads a query. It never waits.
#[derive(Clone, Debug, PartialEq)]
pub struct QueryReading {
    pub status: ReadingStatus,
    /// The latest result, or `Null` if there never was one.
    pub data: Rc<Value>,
    /// Why it failed, if the status is [`ReadingStatus::Error`].
    pub error: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadingStatus {
    /// There is no result yet. One is coming.
    Loading,
    Ready,
    /// No such data mod is installed.
    Missing,
    Error,
}

pub type ActionResult = Result<Value, String>;

/// Called once, with the data mod's next request.
type GiveRequest = Box<dyn FnOnce(Request)>;
/// Hears every query of a data mod that fails now, each time that changes.
type TellFailingQueries = Box<dyn Fn(&str, Vec<String>, &mut gpui::App)>;

pub struct DataMods {
    data_mods: BTreeMap<String, DataMod>,
    kept_results: HashMap<QueryName, KeptResult>,
    tell_failing_queries: TellFailingQueries,
}

struct DataMod {
    state: State,
    offered: OfferedFunctions,
    /// Not given to it yet, oldest first.
    waiting: VecDeque<(Request, Work)>,
    /// Given to it, but not answered.
    given: HashMap<Uuid, Work>,
    /// Set while it has nothing to do.
    give_request: Option<GiveRequest>,
    /// Whether its results may depend on facts of the browser, such as tabs.
    has_read_facts: bool,
    /// What was last told.
    failing_queries: Vec<String>,
}

enum State {
    /// It said what it offers, but hasn't finished starting.
    Starting,
    Running {
        /// Dropping this stops it.
        _keep_running: Box<dyn Any>,
    },
    /// No copy of it works.
    Broken,
}

/// What an answer is for.
enum Work {
    Query(QueryName),
    Action(Box<dyn FnOnce(ActionResult)>),
}

/// One query with its arguments. Views that ask the same thing share a result.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct QueryName {
    data_mod: Rc<str>,
    query: Rc<str>,
    /// As JSON, with the names in order, so that `{a, b}` is the same as `{b, a}`.
    arguments: Rc<str>,
}

struct KeptResult {
    arguments: Value,
    /// `None` until it has worked once.
    data: Option<Rc<Value>>,
    /// Why it failed the last time, if it did.
    error: Option<String>,
    progress: Progress,
    /// What was drawn with it. Each can be upgraded for as long as that may be on
    /// screen.
    read_by: Vec<Weak<()>>,
}

#[derive(Clone, Copy, PartialEq)]
enum Progress {
    Finished,
    /// The data mod hasn't begun, so it will see every change until then.
    Waiting,
    Running {
        request: Uuid,
        /// Something changed since it began.
        run_again: bool,
    },
}

impl KeptResult {
    fn reading(&self) -> QueryReading {
        QueryReading {
            status: match (&self.error, &self.data) {
                (Some(_), _) => ReadingStatus::Error,
                (None, Some(_)) => ReadingStatus::Ready,
                (None, None) => ReadingStatus::Loading,
            },
            data: self.data.clone().unwrap_or_default(),
            error: self.error.clone(),
        }
    }
}

impl QueryName {
    fn key(&self) -> Key {
        Key::DataModResult {
            data_mod: self.data_mod.clone(),
            query: self.query.clone(),
            arguments: self.arguments.clone(),
        }
    }
}

impl DataMods {
    /// `tell_failing_queries` gets a data mod's ID, and why each of its queries
    /// fails. It mustn't use this box.
    pub fn new(tell_failing_queries: impl Fn(&str, Vec<String>, &mut gpui::App) + 'static) -> Self {
        Self {
            data_mods: BTreeMap::new(),
            kept_results: HashMap::new(),
            tell_failing_queries: Box::new(tell_failing_queries),
        }
    }

    // For whoever starts data mods.

    /// Call this once a copy of a data mod works. It runs until `keep_running` is
    /// dropped.
    pub fn set_running(&mut self, data_mod: &str, keep_running: Box<dyn Any>) {
        self.data_mod_or_new(data_mod).state = State::Running {
            _keep_running: keep_running,
        };
    }

    /// Call this if no copy of an installed data mod works.
    pub fn set_broken(&mut self, data_mod: &str) {
        self.data_mod_or_new(data_mod).state = State::Broken;
    }

    fn data_mod_or_new(&mut self, data_mod: &str) -> &mut DataMod {
        let entry = self.data_mods.entry(data_mod.into());
        entry.or_insert_with(|| DataMod {
            state: State::Starting,
            offered: OfferedFunctions::default(),
            waiting: VecDeque::new(),
            given: HashMap::new(),
            give_request: None,
            has_read_facts: false,
            failing_queries: Vec::new(),
        })
    }

    // For data mods.

    /// A data mod says this while it starts, before it asks for requests.
    pub fn set_offered_functions(&mut self, data_mod: &str, offered: OfferedFunctions) {
        self.data_mod_or_new(data_mod).offered = offered;
    }

    /// Gives a data mod its next request, as soon as there is one.
    pub fn give_next_request(&mut self, data_mod: &str, give_request: GiveRequest) {
        if let Some(asking) = self.data_mods.get_mut(data_mod) {
            asking.give_request = Some(give_request);
            self.give_request_if_possible(data_mod);
        }
    }

    /// Takes the answer to a request. Does nothing if nobody needs it any more.
    pub fn answer_request(
        &mut self,
        data_mod: &str,
        request: Uuid,
        answer: ActionResult,
        cx: &mut Context<Self>,
    ) {
        let answering = self.data_mods.get_mut(data_mod);
        let Some(work) = answering.and_then(|data_mod| data_mod.given.remove(&request)) else {
            return;
        };
        match work {
            Work::Query(query) => self.keep_result(query, request, answer, cx),
            Work::Action(when_done) => {
                // Also if it failed, because it may have changed something first.
                self.run_queries_again(data_mod);
                when_done(answer);
            }
        }
        self.tell_failing_queries_if_changed(data_mod, cx);
    }

    /// Notes that a data mod read something that it doesn't own, such as tabs.
    pub fn note_that_facts_were_read(&mut self, data_mod: &str) {
        if let Some(reader) = self.data_mods.get_mut(data_mod) {
            reader.has_read_facts = true;
        }
    }

    /// Call this when something changed that data mods can read but don't own.
    pub fn facts_have_changed(&mut self, cx: &mut Context<Self>) {
        let readers = self.data_mods.iter();
        let readers = readers.filter(|(_, data_mod)| data_mod.has_read_facts);
        let readers: Vec<_> = readers.map(|(id, _)| id.clone()).collect();
        for data_mod in readers {
            self.run_queries_again(&data_mod);
            self.tell_failing_queries_if_changed(&data_mod, cx);
        }
    }

    // For views.

    /// What is known now. The first time, this also asks the data mod.
    ///
    /// `drawing` can be upgraded for as long as what is being drawn may be on
    /// screen. The result is kept until then. Fails if there is no such query.
    pub fn read_query(
        &mut self,
        data_mod: &str,
        query: &str,
        arguments: Value,
        drawing: Weak<()>,
    ) -> Result<QueryReading, String> {
        let name = QueryName {
            data_mod: data_mod.into(),
            query: query.into(),
            arguments: write_with_names_in_order(&arguments).into(),
        };
        read(name.key());
        let Some(asked) = self.data_mods.get_mut(data_mod) else {
            return Ok(QueryReading {
                status: ReadingStatus::Missing,
                data: Rc::default(),
                error: None,
            });
        };
        if matches!(asked.state, State::Broken) {
            return Ok(QueryReading {
                status: ReadingStatus::Error,
                data: Rc::default(),
                error: Some(say_it_is_broken(data_mod)),
            });
        }
        let queries = &asked.offered.queries;
        if !queries.iter().any(|offered| offered == query) {
            return Err(say_what_is_offered(data_mod, "query", query, queries));
        }
        let kept = self.kept_results.entry(name.clone());
        let kept = kept.or_insert_with(|| KeptResult {
            arguments,
            data: None,
            error: None,
            progress: Progress::Finished,
            read_by: Vec::new(),
        });
        // A view may read the same thing many times in one drawing.
        if !kept.read_by.iter().any(|known| known.ptr_eq(&drawing)) {
            kept.read_by.retain(|drawing| drawing.strong_count() > 0);
            kept.read_by.push(drawing);
        }
        let reading = kept.reading();
        if reading.status == ReadingStatus::Loading {
            self.run_query(&name);
        }
        Ok(reading)
    }

    /// Asks a data mod for a change. `when_done` hears how it went, perhaps at
    /// once if the data mod can't be asked. It mustn't use this box.
    pub fn run_action(
        &mut self,
        data_mod: &str,
        action: &str,
        arguments: Value,
        when_done: impl FnOnce(ActionResult) + 'static,
    ) {
        let Some(asked) = self.data_mods.get_mut(data_mod) else {
            let installed: Vec<_> = self.data_mods.keys().cloned().collect();
            return when_done(Err(format!(
                "there is no data mod \"{data_mod}\". {}",
                list_names("Installed", &installed)
            )));
        };
        if matches!(asked.state, State::Broken) {
            return when_done(Err(say_it_is_broken(data_mod)));
        }
        let actions = &asked.offered.actions;
        if !actions.iter().any(|offered| offered == action) {
            let error = say_what_is_offered(data_mod, "action", action, actions);
            return when_done(Err(error));
        }
        let failed = format!("{data_mod}.{action}() failed: ");
        let when_done = move |answer: ActionResult| {
            when_done(answer.map_err(|error| format!("{failed}{error}")));
        };
        let request = Request {
            id: Uuid::now_v7(),
            kind: RequestKind::Action,
            name: action.into(),
            arguments,
        };
        let work = Work::Action(Box::new(when_done));
        asked.waiting.push_back((request, work));
        self.give_request_if_possible(data_mod);
    }

    /// Asks for a query's result, unless that is on its way already.
    fn run_query(&mut self, name: &QueryName) {
        let (Some(kept), Some(data_mod)) = (
            self.kept_results.get_mut(name),
            self.data_mods.get_mut(&*name.data_mod),
        ) else {
            return;
        };
        match &mut kept.progress {
            Progress::Finished => {}
            Progress::Waiting | Progress::Running { .. } => return,
        }
        kept.progress = Progress::Waiting;
        let request = Request {
            id: Uuid::now_v7(),
            kind: RequestKind::Query,
            name: name.query.to_string(),
            arguments: kept.arguments.clone(),
        };
        let work = Work::Query(name.clone());
        data_mod.waiting.push_back((request, work));
        self.give_request_if_possible(&name.data_mod);
    }

    /// Runs all of a data mod's queries whose results are in use, because any of
    /// them may have changed. Forgets the other results.
    fn run_queries_again(&mut self, data_mod: &str) {
        self.kept_results.retain(|name, kept| {
            &*name.data_mod != data_mod
                || kept
                    .read_by
                    .iter()
                    .any(|drawing| drawing.strong_count() > 0)
        });
        let mut finished = Vec::new();
        for (name, kept) in &mut self.kept_results {
            if &*name.data_mod != data_mod {
                continue;
            }
            match &mut kept.progress {
                Progress::Finished => finished.push(name.clone()),
                Progress::Waiting => {}
                Progress::Running { run_again, .. } => *run_again = true,
            }
        }
        for name in finished {
            self.run_query(&name);
        }
    }

    fn give_request_if_possible(&mut self, data_mod: &str) {
        let Some(asked) = self.data_mods.get_mut(data_mod) else {
            return;
        };
        while asked.give_request.is_some()
            && let Some((request, work)) = asked.waiting.pop_front()
        {
            if let Work::Query(name) = &work {
                let kept = self.kept_results.get_mut(name);
                let Some(kept) = kept.filter(|kept| kept.progress == Progress::Waiting) else {
                    continue; // It was forgotten before it began.
                };
                kept.progress = Progress::Running {
                    request: request.id,
                    run_again: false,
                };
            }
            asked.given.insert(request.id, work);
            if let Some(give_request) = asked.give_request.take() {
                give_request(request);
            }
        }
    }

    fn keep_result(
        &mut self,
        name: QueryName,
        answered: Uuid,
        answer: ActionResult,
        cx: &mut Context<Self>,
    ) {
        // It may have been forgotten, and even asked again, since it began.
        let Some(kept) = self.kept_results.get_mut(&name) else {
            return;
        };
        let Progress::Running { request, run_again } = kept.progress else {
            return;
        };
        if request != answered {
            return;
        }
        let before = kept.reading();
        match answer {
            Ok(data) => {
                kept.data = Some(Rc::new(data));
                kept.error = None;
            }
            // The last result that worked stays.
            Err(error) => {
                kept.error = Some(format!(
                    "{}.{}() failed: {error}",
                    name.data_mod, name.query
                ));
            }
        }
        let has_changed = kept.reading() != before;
        kept.progress = Progress::Finished;
        if run_again {
            self.run_query(&name);
        }
        if has_changed {
            // Whoever hears of it may be in the middle of something now.
            cx.defer(move |cx| publish(name.key(), cx));
        }
    }

    fn tell_failing_queries_if_changed(&mut self, data_mod: &str, cx: &mut Context<Self>) {
        let kept = self.kept_results.iter();
        let kept = kept.filter(|(name, _)| &*name.data_mod == data_mod);
        let mut failing: Vec<_> = kept.filter_map(|(_, kept)| kept.error.clone()).collect();
        failing.sort();
        failing.dedup();
        if let Some(told) = self.data_mods.get_mut(data_mod)
            && told.failing_queries != failing
        {
            told.failing_queries.clone_from(&failing);
            (self.tell_failing_queries)(data_mod, failing, cx);
        }
    }
}

fn say_it_is_broken(data_mod: &str) -> String {
    format!(
        "the data mod \"{data_mod}\" isn't running, because no copy of it works. \
         `config-problems` says why"
    )
}

fn say_what_is_offered(data_mod: &str, kind: &str, name: &str, offered: &[String]) -> String {
    format!(
        "the data mod \"{data_mod}\" has no {kind} \"{name}\". {}",
        list_names("It has", offered)
    )
}

fn list_names(introduction: &str, names: &[String]) -> String {
    match names.is_empty() {
        true => format!("{introduction}: none"),
        false => format!("{introduction}: {}", names.join(", ")),
    }
}

fn write_with_names_in_order(value: &Value) -> String {
    fn in_order(value: &Value) -> Value {
        match value {
            Value::Array(items) => items.iter().map(in_order).collect(),
            Value::Object(fields) => {
                let fields: BTreeMap<_, _> = fields.iter().collect();
                let fields = fields.into_iter();
                let fields = fields.map(|(name, value)| (name.clone(), in_order(value)));
                Value::Object(fields.collect())
            }
            other => other.clone(),
        }
    }
    in_order(value).to_string()
}

/// These play both the view and the data mod, so no JavaScript runs.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::reactivity::when_something_changes;
    use gpui::{Entity, TestAppContext, prelude::*};
    use serde_json::json;
    use std::cell::{Cell, RefCell};

    struct Setup {
        data_mods: Entity<DataMods>,
        /// Given to the data mod, and not looked at yet.
        given: Rc<RefCell<VecDeque<Request>>>,
        changes: Rc<Cell<usize>>,
        failing: Rc<RefCell<Vec<String>>>,
    }

    impl Setup {
        /// With one data mod, `notes`.
        fn new(cx: &mut TestAppContext) -> Self {
            let failing = Rc::new(RefCell::new(Vec::new()));
            let heard = failing.clone();
            let tell = move |data_mod: &str, problems: Vec<String>, _: &mut gpui::App| {
                assert_eq!(data_mod, "notes");
                *heard.borrow_mut() = problems;
            };
            let changes = Rc::new(Cell::new(0));
            let counted = changes.clone();
            cx.update(|cx| {
                when_something_changes(move |_, _| counted.set(counted.get() + 1), cx);
            });
            let setup = Self {
                data_mods: cx.new(|_| DataMods::new(tell)),
                given: Rc::default(),
                changes,
                failing,
            };
            setup.data_mods.update(cx, |data_mods, _| {
                let offered = OfferedFunctions {
                    queries: vec!["list".into(), "count".into()],
                    actions: vec!["add".into()],
                };
                data_mods.set_offered_functions("notes", offered);
                data_mods.set_running("notes", Box::new(()));
            });
            setup
        }

        /// Asks for a request, as the data mod, and returns it if there is one.
        fn next_request(&self, cx: &mut TestAppContext) -> Option<Request> {
            let given = self.given.clone();
            self.data_mods.update(cx, |data_mods, _| {
                let give = move |request| given.borrow_mut().push_back(request);
                data_mods.give_next_request("notes", Box::new(give));
            });
            self.given.borrow_mut().pop_front()
        }

        fn answer(&self, request: &Request, answer: ActionResult, cx: &mut TestAppContext) {
            self.data_mods.update(cx, |data_mods, cx| {
                data_mods.answer_request("notes", request.id, answer, cx);
            });
        }

        fn read(
            &self,
            query: &str,
            arguments: Value,
            drawing: &Rc<()>,
            cx: &mut TestAppContext,
        ) -> QueryReading {
            let drawing = Rc::downgrade(drawing);
            self.data_mods.update(cx, |data_mods, _| {
                let reading = data_mods.read_query("notes", query, arguments, drawing);
                reading.unwrap()
            })
        }

        /// Returns where the result will be.
        fn act(
            &self,
            data_mod: &str,
            action: &str,
            cx: &mut TestAppContext,
        ) -> Rc<RefCell<Option<ActionResult>>> {
            let done = Rc::new(RefCell::new(None));
            let heard = done.clone();
            self.data_mods.update(cx, |data_mods, _| {
                let when_done = move |result| *heard.borrow_mut() = Some(result);
                data_mods.run_action(data_mod, action, Value::Null, when_done);
            });
            done
        }
    }

    #[gpui::test]
    fn a_result_is_shared_and_kept(cx: &mut TestAppContext) {
        let setup = Setup::new(cx);
        let drawings = [Rc::new(()), Rc::new(())];
        for (drawing, arguments) in drawings
            .iter()
            .zip([json!({"a": 1, "b": 2}), json!({"b": 2, "a": 1})])
        {
            let reading = setup.read("list", arguments, drawing, cx);
            assert_eq!(reading.status, ReadingStatus::Loading);
        }
        let request = setup.next_request(cx).unwrap();
        assert_eq!(request.kind, RequestKind::Query);
        assert_eq!(request.arguments, json!({"a": 1, "b": 2}));
        assert_eq!(setup.next_request(cx), None);
        setup.answer(&request, Ok(json!(["one"])), cx);
        assert_eq!(setup.changes.get(), 1);

        let reading = setup.read("list", json!({"a": 1, "b": 2}), &drawings[0], cx);
        assert_eq!(reading.status, ReadingStatus::Ready);
        assert_eq!(*reading.data, json!(["one"]));
        assert!(setup.given.borrow().is_empty());
        // Other arguments are another result.
        let reading = setup.read("list", json!({"a": 2}), &drawings[0], cx);
        assert_eq!(reading.status, ReadingStatus::Loading);
    }

    #[gpui::test]
    fn an_action_runs_queries_again_and_only_a_new_result_is_a_change(cx: &mut TestAppContext) {
        let setup = Setup::new(cx);
        let drawing = Rc::new(());
        setup.read("list", Value::Null, &drawing, cx);
        let request = setup.next_request(cx).unwrap();
        setup.answer(&request, Ok(json!(1)), cx);

        for (result, changes) in [(1, 1), (2, 2)] {
            let done = setup.act("notes", "add", cx);
            let action = setup.next_request(cx).unwrap();
            assert_eq!(action.kind, RequestKind::Action);
            // It fails, but may have changed something before that.
            setup.answer(&action, Err("oh no".into()), cx);
            let failed = "notes.add() failed: oh no".to_string();
            assert_eq!(done.take(), Some(Err(failed)));

            let query = setup.next_request(cx).unwrap();
            // Nothing flickers meanwhile.
            let reading = setup.read("list", Value::Null, &drawing, cx);
            assert_eq!(reading.status, ReadingStatus::Ready);
            setup.answer(&query, Ok(json!(result)), cx);
            assert_eq!(setup.changes.get(), changes);
        }
    }

    #[gpui::test]
    fn many_changes_cause_one_run_and_one_during_a_run_causes_another(cx: &mut TestAppContext) {
        let setup = Setup::new(cx);
        let drawing = Rc::new(());
        setup.read("list", Value::Null, &drawing, cx);
        let first = setup.next_request(cx).unwrap();
        setup.answer(&first, Ok(json!(0)), cx);

        for _ in 0..100 {
            setup.act("notes", "add", cx);
        }
        for _ in 0..100 {
            let action = setup.next_request(cx).unwrap();
            assert_eq!(action.kind, RequestKind::Action);
            setup.answer(&action, Ok(Value::Null), cx);
        }
        let query = setup.next_request(cx).unwrap();
        assert_eq!(query.kind, RequestKind::Query);

        // These come after it began.
        for _ in 0..2 {
            setup.act("notes", "add", cx);
            let action = setup.next_request(cx).unwrap();
            setup.answer(&action, Ok(Value::Null), cx);
        }
        assert_eq!(setup.next_request(cx), None);
        setup.answer(&query, Ok(json!(100)), cx);
        let again = setup.given.borrow_mut().pop_front().unwrap();
        assert_eq!(again.kind, RequestKind::Query);
        setup.answer(&again, Ok(json!(102)), cx);
        assert_eq!(setup.next_request(cx), None);
        assert_eq!(setup.changes.get(), 3);
    }

    #[gpui::test]
    fn a_result_that_nothing_on_screen_used_is_forgotten(cx: &mut TestAppContext) {
        let setup = Setup::new(cx);
        let (old_drawing, new_drawing) = (Rc::new(()), Rc::new(()));
        setup.read("list", Value::Null, &old_drawing, cx);
        setup.read("count", Value::Null, &new_drawing, cx);
        for _ in 0..2 {
            let query = setup.next_request(cx).unwrap();
            setup.answer(&query, Ok(json!(1)), cx);
        }
        drop(old_drawing);
        setup.act("notes", "add", cx);
        let action = setup.next_request(cx).unwrap();
        setup.answer(&action, Ok(Value::Null), cx);
        assert_eq!(setup.next_request(cx).unwrap().name, "count");
        assert_eq!(setup.next_request(cx), None);
        let reading = setup.read("list", Value::Null, &new_drawing, cx);
        assert_eq!(reading.status, ReadingStatus::Loading);
    }

    #[gpui::test]
    fn an_answer_to_a_forgotten_request_is_ignored(cx: &mut TestAppContext) {
        let setup = Setup::new(cx);
        let drawing = Rc::new(());
        setup.read("list", Value::Null, &drawing, cx);
        let old = setup.next_request(cx).unwrap();
        drop(drawing);
        setup.act("notes", "add", cx);
        let action = setup.next_request(cx).unwrap();
        setup.answer(&action, Ok(Value::Null), cx);

        let drawing = Rc::new(());
        setup.read("list", Value::Null, &drawing, cx);
        let new = setup.next_request(cx).unwrap();
        setup.answer(&old, Ok(json!("old")), cx);
        let reading = setup.read("list", Value::Null, &drawing, cx);
        assert_eq!(reading.status, ReadingStatus::Loading);
        setup.answer(&new, Ok(json!("new")), cx);
        // Nobody can answer twice.
        setup.answer(&new, Ok(json!("twice")), cx);
        let reading = setup.read("list", Value::Null, &drawing, cx);
        assert_eq!(*reading.data, json!("new"));
    }

    #[gpui::test]
    fn facts_matter_only_to_data_mods_that_read_them(cx: &mut TestAppContext) {
        let setup = Setup::new(cx);
        let drawing = Rc::new(());
        setup.read("list", Value::Null, &drawing, cx);
        let query = setup.next_request(cx).unwrap();
        setup.answer(&query, Ok(json!(1)), cx);
        let change_facts = |cx: &mut TestAppContext| {
            let data_mods = &setup.data_mods;
            data_mods.update(cx, |data_mods, cx| data_mods.facts_have_changed(cx));
        };
        change_facts(cx);
        assert_eq!(setup.next_request(cx), None);

        setup.data_mods.update(cx, |data_mods, _| {
            data_mods.note_that_facts_were_read("notes");
        });
        change_facts(cx);
        assert_eq!(setup.given.borrow_mut().pop_front().unwrap().name, "list");
    }

    #[gpui::test]
    fn a_failing_query_keeps_its_last_result_and_is_told_until_it_works(cx: &mut TestAppContext) {
        let setup = Setup::new(cx);
        let drawing = Rc::new(());
        setup.read("list", Value::Null, &drawing, cx);
        for (answer, status) in [
            (Ok(json!(1)), ReadingStatus::Ready),
            (Err("oh no".to_string()), ReadingStatus::Error),
            (Ok(json!(1)), ReadingStatus::Ready),
        ] {
            let query = setup.next_request(cx).unwrap();
            setup.answer(&query, answer, cx);
            let reading = setup.read("list", Value::Null, &drawing, cx);
            assert_eq!(reading.status, status);
            assert_eq!(*reading.data, json!(1));
            let failing = setup.failing.borrow().clone();
            assert_eq!(Vec::from_iter(reading.error), failing);
            assert_eq!(failing.len(), usize::from(status == ReadingStatus::Error));

            setup.act("notes", "add", cx);
            let action = setup.next_request(cx).unwrap();
            setup.answer(&action, Ok(Value::Null), cx);
        }
    }

    #[gpui::test]
    fn what_can_not_be_asked_says_why(cx: &mut TestAppContext) {
        let setup = Setup::new(cx);
        setup.data_mods.update(cx, |data_mods, _| {
            data_mods.set_broken("broken");
            let drawing = Rc::new(());
            let mut read = |data_mod: &str, query: &str| {
                data_mods.read_query(data_mod, query, Value::Null, Rc::downgrade(&drawing))
            };
            let missing = read("nowhere", "list").unwrap();
            assert_eq!(missing.status, ReadingStatus::Missing);
            let broken = read("broken", "list").unwrap();
            assert_eq!(broken.status, ReadingStatus::Error);
            assert!(broken.error.unwrap().contains("no copy of it works"));
            let misspelled = read("notes", "lsit").unwrap_err();
            assert!(misspelled.ends_with("It has: list, count"), "{misspelled}");
        });
        for (data_mod, action, expected) in [
            ("nowhere", "add", "Installed: broken, notes"),
            ("broken", "add", "no copy of it works"),
            ("notes", "list", "no action \"list\". It has: add"),
        ] {
            let done = setup.act(data_mod, action, cx).take();
            let error = done.unwrap().unwrap_err();
            assert!(error.contains(expected), "{error}");
        }
        assert_eq!(setup.next_request(cx), None);
    }
}
