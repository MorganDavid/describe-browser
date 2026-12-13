//! Data mods: which of them run, the requests they haven't answered yet, and the
//! latest result of each query. Views ask here and data mods answer here, so
//! neither knows the other.
//!
//! It never calls a data mod. Each asks for its next request, and answers it
//! later. Only plain data goes through, so where they run can change without
//! changing this. See docs/11-data-mods-plan.md.

use crate::{
    causes::Chain,
    reactivity::{Key, publish, read},
};
use futures::channel::oneshot;
use gpui::{App, Context, Task};
use serde_json::Value;
use std::{
    any::Any,
    collections::{BTreeMap, HashMap, VecDeque},
    rc::{Rc, Weak},
    time::Duration,
};
use uuid::Uuid;

/// The names of what a data mod offers.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OfferedFunctions {
    pub queries: Vec<String>,
    pub actions: Vec<String>,
    /// What it wants to hear about.
    pub events: Vec<String>,
    /// What it has an opinion about.
    pub decisions: Vec<String>,
    /// What it adds to the menu bar: a name, and the action that it runs.
    pub menu_items: Vec<(String, String)>,
}

/// Something for a data mod to do. It must answer with the same ID.
#[derive(Clone, Debug, PartialEq)]
pub struct Request {
    pub id: Uuid,
    pub kind: RequestKind,
    /// Of the query, action, event or decision.
    pub name: String,
    /// `Null` if there were none.
    pub arguments: Value,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RequestKind {
    Query,
    Action,
    /// Something happened. The answer has no result.
    Event,
    /// What should happen? `Null` means that it has no opinion.
    Decision,
}

impl RequestKind {
    /// A data mod does only one of these at a time.
    fn may_change_things(self) -> bool {
        match self {
            Self::Action | Self::Event => true,
            Self::Query | Self::Decision => false,
        }
    }
}

/// What a view gets when it reads a query. It never waits.
#[derive(Clone, Debug, PartialEq)]
pub struct QueryReading {
    pub status: ReadingStatus,
    /// The latest result, or `Null` if there never was one.
    pub data: Rc<Value>,
    /// Why it failed, if it did.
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
    /// The data mod froze and was stopped, so this can't be read.
    Stopped,
}

pub type ActionResult = Result<Value, String>;

/// How long a data mod may take to answer. gpui-shell stops code that never ends,
/// but doesn't notice an `await` that never does.
const LONGEST_ANSWER: Duration = Duration::from_secs(10);
/// How many events may wait for one data mod that is busy or stopped.
const MOST_WAITING_EVENTS: usize = 1000;
/// How many actions one data mod may have asked for later.
const MOST_LATER_ACTIONS: usize = 1000;
/// After this long, an action isn't part of what led to it. A mod that repeats something
/// this slowly does no harm.
const A_NEW_BEGINNING_AFTER: Duration = Duration::from_secs(60);
/// How long a decision may take in total. Someone is waiting to see what happens.
const LONGEST_DECISION: Duration = Duration::from_millis(150);

/// Called once, with the data mod's next request.
type GiveRequest = Box<dyn FnOnce(Request)>;
type TellNews = Box<dyn Fn(&str, DataModNews, &mut App)>;
/// Called if an answer to a decision is the best one.
type UseAnswer = Box<dyn FnOnce()>;
/// Understands an answer to a decision, or says what is wrong with it.
type UnderstandAnswer = Box<dyn Fn(&Value, &App) -> Result<UseAnswer, String>>;

/// What whoever made this box hears about a data mod.
#[derive(Debug, PartialEq)]
pub enum DataModNews {
    /// Why each of its queries that fails now does. Told each time that changes.
    FailingQueries(Vec<String>),
    /// Something went wrong with an event or a decision. Whoever asked carries on
    /// without it, so nobody else says so.
    EventProblem(String),
    /// This version never answered a request. It still runs: call
    /// [`DataMods::stop_frozen`].
    NeverAnswered { version: Rc<str>, problem: String },
}

pub struct DataMods {
    data_mods: BTreeMap<String, DataMod>,
    kept_results: HashMap<QueryName, KeptResult>,
    open_decisions: HashMap<Uuid, OpenDecision>,
    later_actions: HashMap<LaterAction, Task<()>>,
    tell: TellNews,
}

/// An action that a data mod asked itself for. Asking again for the same one with the same
/// arguments only moves it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct LaterAction {
    data_mod: String,
    action: String,
    /// As JSON, with the names in order.
    arguments: String,
}

/// Something that data mods were asked, and that isn't decided yet.
struct OpenDecision {
    name: String,
    /// The one that counts most comes first.
    asked: Vec<AskedMod>,
    understand: UnderstandAnswer,
    /// Dropping this stops the clock.
    _time_limit: Task<()>,
}

struct AskedMod {
    data_mod: String,
    opinion: Opinion,
}

enum Opinion {
    NotKnownYet,
    None,
    Some(UseAnswer),
}

struct DataMod {
    state: State,
    /// It said what it offers, but hasn't taken over yet.
    next_version: Option<Version>,
    /// Not given to it yet, oldest first.
    waiting: VecDeque<(Request, Work, Chain)>,
    /// Given to it, but not answered.
    given: HashMap<Uuid, GivenRequest>,
    /// What was last told.
    failing_queries: Vec<String>,
    /// The events that the latest version wants to hear about. They wait if it doesn't
    /// run now.
    listens_to: Vec<String>,
}

enum State {
    /// Nothing has run yet.
    New,
    Running(Version),
    /// No copy of it works.
    Broken,
    /// It froze, and mustn't run until its code is saved.
    Stopped,
}

/// One loading of a data mod.
struct Version {
    id: Rc<str>,
    offered: OfferedFunctions,
    /// Whether it is your copy. What those say about decisions counts first.
    is_yours: bool,
    /// Set while it has nothing to do.
    give_request: Option<GiveRequest>,
    /// Whether its results may depend on facts of the browser, such as tabs.
    has_read_facts: bool,
    /// Dropping this stops it.
    _keep_running: Option<Box<dyn Any>>,
}

struct GivenRequest {
    kind: RequestKind,
    name: String,
    work: Work,
    /// What led to this, and this itself.
    chain: Chain,
    /// Dropping this stops the clock.
    _time_limit: Task<()>,
}

/// What an answer is for.
enum Work {
    Query(QueryName),
    Action(Box<dyn FnOnce(ActionResult)>),
    Event,
    /// The ID of an [`OpenDecision`].
    Decision(Uuid),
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
    fn has_nothing_yet(&self) -> bool {
        self.data.is_none() && self.error.is_none()
    }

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

impl OpenDecision {
    /// Only its first answer counts.
    fn note(&mut self, data_mod: &str, opinion: Opinion) {
        let mut asked = self.asked.iter_mut();
        if let Some(asked) = asked.find(|asked| asked.data_mod == data_mod)
            && matches!(asked.opinion, Opinion::NotKnownYet)
        {
            asked.opinion = opinion;
        }
    }

    /// Whether everyone who counts more than the best answer so far has spoken.
    fn is_decided(&self) -> bool {
        let mut opinions = self.asked.iter().map(|asked| &asked.opinion);
        let first = opinions.find(|opinion| !matches!(opinion, Opinion::None));
        !matches!(first, Some(Opinion::NotKnownYet))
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

impl DataMod {
    fn new() -> Self {
        Self {
            state: State::New,
            next_version: None,
            waiting: VecDeque::new(),
            given: HashMap::new(),
            failing_queries: Vec::new(),
            listens_to: Vec::new(),
        }
    }

    fn running(&mut self) -> Option<&mut Version> {
        match &mut self.state {
            State::Running(version) => Some(version),
            State::New | State::Broken | State::Stopped => None,
        }
    }

    /// Forgets every request, and tells whoever asked for an action why. Events that it
    /// never saw stay, for the next version.
    fn fail_all_requests(&mut self, error: &str) {
        let given = self.given.drain().map(|(_, given)| given.work);
        let mut failed: Vec<_> = given.collect();
        for (request, work, chain) in std::mem::take(&mut self.waiting) {
            match work {
                Work::Event => self.waiting.push_back((request, work, chain)),
                Work::Query(_) | Work::Action(_) | Work::Decision(_) => failed.push(work),
            }
        }
        for work in failed {
            if let Work::Action(when_done) = work {
                when_done(Err(error.into()));
            }
        }
    }
}

impl DataMods {
    /// `tell` gets a data mod's ID and what happened. It mustn't use this box.
    pub fn new(tell: impl Fn(&str, DataModNews, &mut App) + 'static) -> Self {
        Self {
            data_mods: BTreeMap::new(),
            kept_results: HashMap::new(),
            open_decisions: HashMap::new(),
            later_actions: HashMap::new(),
            tell: Box::new(tell),
        }
    }

    // For whoever starts data mods.

    /// Call this once a version of a data mod works. It takes over from the one
    /// before it, and runs until `keep_running` is dropped. If it `is_yours`, its
    /// decisions come before those of shipped ones.
    ///
    /// Results in use stay until the new version has answered. Actions that the old
    /// one hadn't finished fail, because some of their changes may have been made.
    pub fn set_running(
        &mut self,
        data_mod: &str,
        version: &str,
        is_yours: bool,
        keep_running: Box<dyn Any>,
        cx: &mut Context<Self>,
    ) {
        let entry = self.data_mod_or_new(data_mod);
        let next = entry.next_version.take_if(|next| *next.id == *version);
        let Some(mut next) = next else {
            return;
        };
        next._keep_running = Some(keep_running);
        next.is_yours = is_yours;
        let offered = next.offered.clone();
        entry.listens_to.clone_from(&offered.events);
        entry.state = State::Running(next);
        for (_, given) in entry.given.drain() {
            if let Work::Action(when_done) = given.work {
                when_done(Err(
                    "the data mod was reloaded before this finished. Some of \
                               its changes may already have been made"
                        .into(),
                ));
            }
        }
        // Actions that the old version never saw are for the new one.
        for (request, work, chain) in std::mem::take(&mut entry.waiting) {
            match work {
                // Whoever asks for a decision can't wait for a new version.
                Work::Query(_) | Work::Decision(_) => {}
                Work::Event if !offered.events.contains(&request.name) => {}
                Work::Action(when_done) if !offered.actions.contains(&request.name) => {
                    let actions = &offered.actions;
                    let error = say_what_is_offered(data_mod, "action", &request.name, actions);
                    when_done(Err(error));
                }
                Work::Action(_) | Work::Event => {
                    entry.waiting.push_back((request, work, chain));
                }
            }
        }
        self.kept_results.retain(|name, kept| {
            let is_of_this_one = &*name.data_mod == data_mod;
            if is_of_this_one {
                kept.progress = Progress::Finished;
            }
            !is_of_this_one || offered.queries.iter().any(|query| **query == *name.query)
        });
        self.expect_no_opinion_of(data_mod);
        self.run_queries_again(data_mod, cx);
        self.give_request_if_possible(data_mod, cx);
        self.tell_failing_queries_if_changed(data_mod, cx);
        publish_soon(Key::DataMod(data_mod.into()), cx);
    }

    /// Call this if no copy of an installed data mod works, and none is running.
    pub fn set_broken(&mut self, data_mod: &str, cx: &mut Context<Self>) {
        self.stop(data_mod, State::Broken, &say_it_is_broken(data_mod), cx);
    }

    /// Call this if this version takes too long. It stays stopped until
    /// [`Self::set_running`]. Returns what it was doing, or `None` if it isn't the one
    /// that runs.
    pub fn stop_frozen(
        &mut self,
        data_mod: &str,
        version: &str,
        cx: &mut Context<Self>,
    ) -> Option<Vec<String>> {
        let frozen = self.data_mods.get_mut(data_mod)?;
        frozen.running().filter(|running| *running.id == *version)?;
        let mut was_doing: Vec<_> = frozen.given.values().map(describe_request).collect();
        was_doing.sort();
        let error = "the data mod froze and was stopped before this finished. Some of its \
                     changes may already have been made";
        self.stop(data_mod, State::Stopped, error, cx);
        Some(was_doing)
    }

    /// Call this when a data mod isn't installed any more.
    pub fn remove(&mut self, data_mod: &str, cx: &mut Context<Self>) {
        self.stop(data_mod, State::New, "the data mod was removed", cx);
        self.kept_results
            .retain(|name, _| &*name.data_mod != data_mod);
        self.data_mods.remove(data_mod);
        self.later_actions
            .retain(|later, _| later.data_mod != data_mod);
    }

    pub fn is_running(&self, data_mod: &str) -> bool {
        let data_mod = self.data_mods.get(data_mod);
        data_mod.is_some_and(|data_mod| matches!(data_mod.state, State::Running(_)))
    }

    /// Every data mod that is installed, whether or not it works.
    pub fn installed(&self) -> impl Iterator<Item = &String> {
        self.data_mods.keys()
    }

    /// What data mods that run add to the menu bar: its ID, a name and an action. A change
    /// is told as [`Key::DataMod`].
    pub fn list_menu_items(&self) -> Vec<(String, String, String)> {
        let mut items = Vec::new();
        for (id, data_mod) in &self.data_mods {
            if let State::Running(version) = &data_mod.state {
                let offered = version.offered.menu_items.iter();
                items.extend(
                    offered.map(|(name, action)| (id.clone(), name.clone(), action.clone())),
                );
            }
        }
        items
    }

    /// Results that views have stay, but nothing runs.
    fn stop(&mut self, data_mod: &str, state: State, error: &str, cx: &mut Context<Self>) {
        let entry = self.data_mod_or_new(data_mod);
        entry.state = state;
        entry.next_version = None;
        entry.fail_all_requests(error);
        self.expect_no_opinion_of(data_mod);
        for (name, kept) in &mut self.kept_results {
            if &*name.data_mod == data_mod {
                kept.progress = Progress::Finished;
                // Why it stopped matters now, and whoever stopped it tells that.
                kept.error = None;
            }
        }
        self.tell_failing_queries_if_changed(data_mod, cx);
        publish_soon(Key::DataMod(data_mod.into()), cx);
    }

    fn data_mod_or_new(&mut self, data_mod: &str) -> &mut DataMod {
        let entry = self.data_mods.entry(data_mod.into());
        entry.or_insert_with(DataMod::new)
    }

    // For data mods. Each call says which version it comes from, because a new one
    // starts while the old one still runs.

    /// A data mod says this while it starts, before it asks for requests.
    pub fn set_offered_functions(
        &mut self,
        data_mod: &str,
        version: &str,
        offered: OfferedFunctions,
    ) {
        self.data_mod_or_new(data_mod).next_version = Some(Version {
            id: version.into(),
            offered,
            is_yours: false,
            give_request: None,
            has_read_facts: false,
            _keep_running: None,
        });
    }

    /// Gives a data mod its next request, as soon as there is one and it has taken
    /// over.
    pub fn give_next_request(
        &mut self,
        data_mod: &str,
        version: &str,
        give_request: GiveRequest,
        cx: &mut Context<Self>,
    ) {
        if let Some(asking) = self.version(data_mod, version) {
            asking.give_request = Some(give_request);
            self.give_request_if_possible(data_mod, cx);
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
        // Requests of a version that was replaced aren't here any more.
        let Some(given) = answering.and_then(|data_mod| data_mod.given.remove(&request)) else {
            return;
        };
        match given.work {
            Work::Query(query) => self.keep_result(query, request, answer, cx),
            Work::Action(when_done) => {
                // Also if it failed, because it may have changed something first.
                self.run_queries_again(data_mod, cx);
                when_done(answer);
                // The next action was waiting for this one.
                self.give_request_if_possible(data_mod, cx);
            }
            Work::Event => {
                self.run_queries_again(data_mod, cx);
                if let Err(error) = answer {
                    let problem = format!("it failed to handle {}: {error}", given.name);
                    (self.tell)(data_mod, DataModNews::EventProblem(problem), cx);
                }
                self.give_request_if_possible(data_mod, cx);
            }
            Work::Decision(decision) => {
                self.note_opinion(data_mod, &given.name, decision, answer, cx);
            }
        }
        self.tell_failing_queries_if_changed(data_mod, cx);
    }

    /// The action or event that this version hasn't answered, and what led to it. Only
    /// while there is one may it change anything. A query that did would run again
    /// because of it, forever.
    pub fn what_may_change_things(&self, data_mod: &str, version: &str) -> Option<&Chain> {
        let data_mod = self.data_mods.get(data_mod)?;
        let is_this_one = match &data_mod.state {
            State::Running(running) => *running.id == *version,
            State::New | State::Broken | State::Stopped => false,
        };
        let mut given = data_mod.given.values().filter(|_| is_this_one);
        let given = given.find(|given| given.kind.may_change_things())?;
        Some(&given.chain)
    }

    /// Notes that a data mod read something that it doesn't own, such as tabs.
    pub fn note_that_facts_were_read(&mut self, data_mod: &str, version: &str) {
        if let Some(reader) = self.version(data_mod, version) {
            reader.has_read_facts = true;
        }
    }

    /// This version, if it runs or may take over soon.
    fn version(&mut self, data_mod: &str, version: &str) -> Option<&mut Version> {
        let data_mod = self.data_mods.get_mut(data_mod)?;
        let running = match &mut data_mod.state {
            State::Running(running) => Some(running),
            State::New | State::Broken | State::Stopped => None,
        };
        let mut versions = running.into_iter().chain(&mut data_mod.next_version);
        versions.find(|known| *known.id == *version)
    }

    /// Call this when something changed that data mods can read but don't own.
    pub fn facts_have_changed(&mut self, cx: &mut Context<Self>) {
        let readers = self.data_mods.iter();
        let readers = readers.filter(|(_, data_mod)| match &data_mod.state {
            State::Running(version) => version.has_read_facts,
            State::New | State::Broken | State::Stopped => false,
        });
        let readers: Vec<_> = readers.map(|(id, _)| id.clone()).collect();
        for data_mod in readers {
            self.run_queries_again(&data_mod, cx);
            self.tell_failing_queries_if_changed(&data_mod, cx);
        }
    }

    /// Tells every data mod that wants to know that something happened. Each hears of
    /// events one at a time, in this order, and between its actions. `chain` led to it.
    ///
    /// One that was stopped or is being replaced hears of it later.
    pub fn tell_event(
        &mut self,
        event: &str,
        arguments: &Value,
        chain: &Chain,
        cx: &mut Context<Self>,
    ) {
        let data_mods = self.data_mods.iter_mut();
        let listeners = data_mods.filter(|(_, data_mod)| {
            let mut listens_to = data_mod.listens_to.iter();
            listens_to.any(|listens_to| listens_to == event)
        });
        let mut told = Vec::new();
        let mut missed_some = Vec::new();
        for (id, data_mod) in listeners {
            let is_event = |(_, work, _): &(Request, Work, Chain)| matches!(work, Work::Event);
            let waiting = data_mod.waiting.iter().filter(|waiting| is_event(waiting));
            if waiting.count() >= MOST_WAITING_EVENTS
                && let Some(oldest) = data_mod.waiting.iter().position(is_event)
            {
                data_mod.waiting.remove(oldest);
                missed_some.push(id.clone());
            }
            let request = Request {
                id: Uuid::now_v7(),
                kind: RequestKind::Event,
                name: event.into(),
                arguments: arguments.clone(),
            };
            let waiting = (request, Work::Event, chain.clone());
            data_mod.waiting.push_back(waiting);
            told.push(id.clone());
        }
        for data_mod in told {
            self.give_request_if_possible(&data_mod, cx);
        }
        for data_mod in missed_some {
            let problem = format!(
                "it missed events, because more than {MOST_WAITING_EVENTS} were waiting \
                 for it. The oldest were dropped"
            );
            (self.tell)(&data_mod, DataModNews::EventProblem(problem), cx);
        }
    }

    /// Asks every data mod that has an opinion about this, all at the same time.
    /// Returns `false` if there is none, and then nothing happens.
    ///
    /// Otherwise the first answer that `understand` accepts is used within
    /// [`LONGEST_DECISION`]: yours by name, and then the shipped ones by name. If nobody
    /// says anything useful in time, `understand` is dropped without using one. It
    /// mustn't use this box.
    pub fn ask_for_decision(
        &mut self,
        name: &str,
        arguments: &Value,
        understand: impl Fn(&Value, &App) -> Result<UseAnswer, String> + 'static,
        cx: &mut Context<Self>,
    ) -> bool {
        let running = self.data_mods.iter().filter_map(|(id, data_mod)| {
            let State::Running(version) = &data_mod.state else {
                return None;
            };
            let has_opinion = version.offered.decisions.iter().any(|known| known == name);
            has_opinion.then(|| (!version.is_yours, id.clone()))
        });
        let mut in_order: Vec<_> = running.collect();
        in_order.sort();
        if in_order.is_empty() {
            return false;
        }
        let decision = Uuid::now_v7();
        let time_limit = cx.spawn(async move |data_mods, cx| {
            cx.background_executor().timer(LONGEST_DECISION).await;
            let decide = |data_mods: &mut Self, cx: &mut Context<Self>| {
                data_mods.tell_who_took_too_long(decision, cx);
                data_mods.decide(decision);
            };
            data_mods.update(cx, decide).ok();
        });
        for (_, id) in &in_order {
            let request = Request {
                id: Uuid::now_v7(),
                kind: RequestKind::Decision,
                name: name.into(),
                arguments: arguments.clone(),
            };
            let waiting = (request, Work::Decision(decision), Chain::default());
            self.data_mod_or_new(id).waiting.push_back(waiting);
        }
        let asked = in_order.iter().map(|(_, id)| AskedMod {
            data_mod: id.clone(),
            opinion: Opinion::NotKnownYet,
        });
        let open = OpenDecision {
            name: name.into(),
            asked: asked.collect(),
            understand: Box::new(understand),
            _time_limit: time_limit,
        };
        self.open_decisions.insert(decision, open);
        for (_, id) in in_order {
            self.give_request_if_possible(&id, cx);
        }
        true
    }

    /// Takes one answer, and decides if the others can't change the outcome any more.
    fn note_opinion(
        &mut self,
        data_mod: &str,
        name: &str,
        decision: Uuid,
        answer: ActionResult,
        cx: &mut Context<Self>,
    ) {
        let Some(open) = self.open_decisions.get_mut(&decision) else {
            // Too late for an opinion, but a mistake is still worth knowing.
            if let Err(error) = answer {
                let problem = format!("it failed to answer {name}, also too late: {error}");
                (self.tell)(data_mod, DataModNews::EventProblem(problem), cx);
            }
            return;
        };
        let (opinion, problem) = match answer {
            Ok(Value::Null) => (Opinion::None, None),
            Ok(answer) => match (open.understand)(&answer, cx) {
                Ok(use_answer) => (Opinion::Some(use_answer), None),
                Err(error) => {
                    let problem = format!("its answer to {} was ignored: {error}", open.name);
                    (Opinion::None, Some(problem))
                }
            },
            Err(error) => {
                let problem = format!("it failed to answer {}: {error}", open.name);
                (Opinion::None, Some(problem))
            }
        };
        open.note(data_mod, opinion);
        let is_decided = open.is_decided();
        if let Some(problem) = problem {
            (self.tell)(data_mod, DataModNews::EventProblem(problem), cx);
        }
        if is_decided {
            self.decide(decision);
        }
    }

    /// Says nothing about a data mod that never got the question, because another one
    /// kept everything busy.
    fn tell_who_took_too_long(&self, decision: Uuid, cx: &mut Context<Self>) {
        for (id, data_mod) in &self.data_mods {
            let mut given = data_mod.given.values();
            let late =
                given.find(|given| matches!(given.work, Work::Decision(id) if id == decision));
            if let Some(late) = late {
                let problem = format!(
                    "it took longer than {} milliseconds to answer {}, so its answer was ignored",
                    LONGEST_DECISION.as_millis(),
                    late.name
                );
                (self.tell)(id, DataModNews::EventProblem(problem), cx);
            }
        }
    }

    /// Uses the best answer so far.
    fn decide(&mut self, decision: Uuid) {
        let Some(open) = self.open_decisions.remove(&decision) else {
            return;
        };
        let mut opinions = open.asked.into_iter().map(|asked| asked.opinion);
        let best = opinions.find_map(|opinion| match opinion {
            Opinion::Some(use_answer) => Some(use_answer),
            Opinion::None | Opinion::NotKnownYet => None,
        });
        if let Some(use_answer) = best {
            use_answer();
        }
    }

    /// Call this when a data mod has forgotten its requests.
    fn expect_no_opinion_of(&mut self, data_mod: &str) {
        let mut decided = Vec::new();
        for (decision, open) in &mut self.open_decisions {
            open.note(data_mod, Opinion::None);
            if open.is_decided() {
                decided.push(*decision);
            }
        }
        for decision in decided {
            self.decide(decision);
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
        cx: &mut Context<Self>,
    ) -> Result<QueryReading, String> {
        let name = QueryName {
            data_mod: data_mod.into(),
            query: query.into(),
            arguments: write_with_names_in_order(&arguments).into(),
        };
        read(Key::DataMod(name.data_mod.clone()));
        read(name.key());
        let not_running = |status, error| QueryReading {
            status,
            data: Rc::default(),
            error,
        };
        let Some(asked) = self.data_mods.get_mut(data_mod) else {
            return Ok(not_running(ReadingStatus::Missing, None));
        };
        let running = match &asked.state {
            State::Running(version) => version,
            State::Stopped => {
                let kept = self.kept_results.get(&name);
                let data = kept.and_then(|kept| kept.data.clone());
                return Ok(QueryReading {
                    data: data.unwrap_or_default(),
                    ..not_running(ReadingStatus::Stopped, Some(say_it_froze(data_mod)))
                });
            }
            State::New | State::Broken => {
                let error = say_it_is_broken(data_mod);
                return Ok(not_running(ReadingStatus::Error, Some(error)));
            }
        };
        let queries = &running.offered.queries;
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
            self.run_query(&name, cx);
        }
        Ok(reading)
    }

    /// Asks a data mod for a change. `when_done` hears how it went, perhaps at
    /// once if the data mod can't be asked. It mustn't use this box.
    ///
    /// A data mod gets one action at a time, in the order they were asked for. So an
    /// action can read something, wait, and save it, without another in between.
    pub fn run_action(
        &mut self,
        data_mod: &str,
        action: &str,
        arguments: Value,
        when_done: impl FnOnce(ActionResult) + 'static,
        cx: &mut Context<Self>,
    ) {
        // A click led to it, so nothing came before.
        let chain = Chain::default();
        self.run_action_in_chain(data_mod, action, arguments, chain, when_done, cx);
    }

    /// Runs an action that nobody waits for, such as from the menu bar. If it fails, that is
    /// told as an [`DataModNews::EventProblem`].
    pub fn run_action_for_nobody(
        &mut self,
        data_mod: &str,
        action: &str,
        arguments: Value,
        chain: Chain,
        cx: &mut Context<Self>,
    ) {
        let (sender, answer) = oneshot::channel();
        let when_done = move |result: ActionResult| {
            sender.send(result).ok();
        };
        self.run_action_in_chain(data_mod, action, arguments, chain, when_done, cx);
        let data_mod = data_mod.to_string();
        cx.spawn(async move |data_mods, cx| {
            if let Ok(Err(problem)) = answer.await {
                let tell = |data_mods: &mut Self, cx: &mut Context<Self>| {
                    (data_mods.tell)(&data_mod, DataModNews::EventProblem(problem), cx);
                };
                data_mods.update(cx, tell).ok();
            }
        })
        .detach();
    }

    /// Runs an action of a data mod after a while, for that data mod itself. It waits longer
    /// if the data mod can't run then, and is forgotten when the browser quits or the data
    /// mod is removed. `chain` led to it.
    pub fn run_action_later(
        &mut self,
        data_mod: &str,
        action: &str,
        arguments: Value,
        after: Duration,
        chain: Chain,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let known = self.data_mods.get_mut(data_mod);
        if let Some(running) = known.and_then(DataMod::running) {
            let actions = &running.offered.actions;
            if !actions.iter().any(|offered| offered == action) {
                return Err(say_what_is_offered(data_mod, "action", action, actions));
            }
        }
        let later = LaterAction {
            data_mod: data_mod.into(),
            action: action.into(),
            arguments: write_with_names_in_order(&arguments),
        };
        let of_this_one = self.later_actions.keys();
        let of_this_one = of_this_one.filter(|known| known.data_mod == data_mod);
        if !self.later_actions.contains_key(&later) && of_this_one.count() >= MOST_LATER_ACTIONS {
            return Err(format!(
                "{MOST_LATER_ACTIONS} actions of \"{data_mod}\" are waiting already"
            ));
        }
        let chain = match after >= A_NEW_BEGINNING_AFTER {
            true => Chain::default(),
            false => chain,
        };
        let asked = later.clone();
        let task = cx.spawn(async move |data_mods, cx| {
            cx.background_executor().timer(after).await;
            loop {
                let run = |data_mods: &mut Self, cx: &mut Context<Self>| {
                    if !data_mods.is_running(&asked.data_mod) {
                        return None;
                    }
                    let (chain, arguments) = (chain.clone(), arguments.clone());
                    let LaterAction {
                        data_mod, action, ..
                    } = &asked;
                    // Before it runs, because it may ask for itself again.
                    let this_task = data_mods.later_actions.remove(&asked);
                    data_mods.run_action_for_nobody(data_mod, action, arguments, chain, cx);
                    Some(this_task)
                };
                match data_mods.update(cx, run) {
                    // It may be fixed soon.
                    Ok(None) => cx.background_executor().timer(A_NEW_BEGINNING_AFTER).await,
                    // Not dropped any sooner, because that would stop this.
                    Ok(Some(this_task)) => return drop(this_task),
                    Err(_) => return,
                }
            }
        });
        self.later_actions.insert(later, task);
        Ok(())
    }

    fn run_action_in_chain(
        &mut self,
        data_mod: &str,
        action: &str,
        arguments: Value,
        chain: Chain,
        when_done: impl FnOnce(ActionResult) + 'static,
        cx: &mut Context<Self>,
    ) {
        let Some(asked) = self.data_mods.get_mut(data_mod) else {
            let installed: Vec<_> = self.data_mods.keys().cloned().collect();
            return when_done(Err(format!(
                "there is no data mod \"{data_mod}\". {}",
                list_names("Installed", &installed)
            )));
        };
        let actions = match &asked.state {
            State::Running(version) => &version.offered.actions,
            State::Stopped => {
                let error = format!(
                    "{data_mod}.{action}() can't run, because the data mod froze and was stopped"
                );
                return when_done(Err(error));
            }
            State::New | State::Broken => return when_done(Err(say_it_is_broken(data_mod))),
        };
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
        asked.waiting.push_back((request, work, chain));
        self.give_request_if_possible(data_mod, cx);
    }

    /// Asks for a query's result, unless that is on its way already.
    fn run_query(&mut self, name: &QueryName, cx: &mut Context<Self>) {
        let (Some(kept), Some(data_mod)) = (
            self.kept_results.get_mut(name),
            self.data_mods.get_mut(&*name.data_mod),
        ) else {
            return;
        };
        if kept.progress != Progress::Finished || data_mod.running().is_none() {
            return;
        }
        kept.progress = Progress::Waiting;
        let request = Request {
            id: Uuid::now_v7(),
            kind: RequestKind::Query,
            name: name.query.to_string(),
            arguments: kept.arguments.clone(),
        };
        let work = Work::Query(name.clone());
        data_mod
            .waiting
            .push_back((request, work, Chain::default()));
        self.give_request_if_possible(&name.data_mod, cx);
    }

    /// Runs all of a data mod's queries whose results are in use, because any of
    /// them may have changed. Forgets the other results.
    fn run_queries_again(&mut self, data_mod: &str, cx: &mut Context<Self>) {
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
            self.run_query(&name, cx);
        }
    }

    fn give_request_if_possible(&mut self, data_mod: &str, cx: &mut Context<Self>) {
        let Some(asked) = self.data_mods.get_mut(data_mod) else {
            return;
        };
        let State::Running(version) = &mut asked.state else {
            return;
        };
        while version.give_request.is_some() {
            let mut given = asked.given.values();
            let is_acting = given.any(|given| given.kind.may_change_things());
            // While an action or event runs, only a query that has no result yet may pass. The
            // others would run for nothing, and again once the action is done.
            let mut waiting = asked.waiting.iter();
            let is_decision =
                |(_, work, _): &(Request, Work, Chain)| matches!(work, Work::Decision(_));
            let decision = waiting.clone().position(is_decision);
            let next = waiting.position(|(_, work, _)| match work {
                Work::Decision(_) => true,
                Work::Action(_) | Work::Event => !is_acting,
                Work::Query(name) => {
                    let kept = self.kept_results.get(name);
                    !is_acting || kept.is_none_or(KeptResult::has_nothing_yet)
                }
            });
            // Someone waits for a decision, so it comes before everything.
            let next = decision.or(next);
            let Some((request, work, chain)) = next.and_then(|next| asked.waiting.remove(next))
            else {
                return;
            };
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
            if matches!(&work, Work::Decision(id) if !self.open_decisions.contains_key(id)) {
                continue; // It was decided before this one began.
            }
            let given = GivenRequest {
                kind: request.kind,
                name: request.name.clone(),
                work,
                chain: chain.with_step(data_mod, &request.name),
                _time_limit: limit_time(data_mod, &version.id, request.id, cx),
            };
            asked.given.insert(request.id, given);
            if let Some(give_request) = version.give_request.take() {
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
            self.run_query(&name, cx);
        }
        if has_changed {
            publish_soon(name.key(), cx);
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
            (self.tell)(data_mod, DataModNews::FailingQueries(failing), cx);
        }
    }

    /// Call this when a request has had all the time it gets.
    fn tell_if_unanswered(
        &self,
        data_mod: &str,
        version: Rc<str>,
        request: Uuid,
        cx: &mut Context<Self>,
    ) {
        let asked = self.data_mods.get(data_mod);
        let Some(given) = asked.and_then(|asked| asked.given.get(&request)) else {
            return;
        };
        let problem = format!(
            "{} didn't answer within {} seconds. Check for an `await` that never ends",
            describe_request(given),
            LONGEST_ANSWER.as_secs()
        );
        let news = DataModNews::NeverAnswered { version, problem };
        (self.tell)(data_mod, news, cx);
    }
}

fn limit_time(
    data_mod: &str,
    version: &Rc<str>,
    request: Uuid,
    cx: &mut Context<DataMods>,
) -> Task<()> {
    let (data_mod, version) = (data_mod.to_string(), version.clone());
    cx.spawn(async move |data_mods, cx| {
        cx.background_executor().timer(LONGEST_ANSWER).await;
        let tell = |data_mods: &mut DataMods, cx: &mut Context<DataMods>| {
            data_mods.tell_if_unanswered(&data_mod, version, request, cx);
        };
        data_mods.update(cx, tell).ok();
    })
}

/// Whoever hears of it may be in the middle of something now.
fn publish_soon(key: Key, cx: &mut Context<DataMods>) {
    cx.defer(move |cx| publish(key, cx));
}

fn describe_request(given: &GivenRequest) -> String {
    let kind = match given.kind {
        RequestKind::Query => "query",
        RequestKind::Action => "action",
        RequestKind::Event => "event",
        RequestKind::Decision => "decision",
    };
    format!("the {kind} \"{}\"", given.name)
}

/// Short, because the window shows it. The problem list has the details.
pub fn say_it_froze(data_mod: &str) -> String {
    format!(
        "{data_mod} froze, so it was stopped. Ask your agent to run `change-browse config-problems`."
    )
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

    type VersionAndProblem = (Rc<str>, String);

    struct Setup {
        data_mods: Entity<DataMods>,
        /// Given to the data mod, and not looked at yet.
        given: Rc<RefCell<VecDeque<Request>>>,
        changes: Rc<Cell<usize>>,
        failing: Rc<RefCell<Vec<String>>>,
        frozen: Rc<RefCell<Vec<VersionAndProblem>>>,
        event_problems: Rc<RefCell<Vec<String>>>,
    }

    impl Setup {
        /// With one data mod, `notes`.
        fn new(cx: &mut TestAppContext) -> Self {
            let failing = Rc::new(RefCell::new(Vec::new()));
            let heard = failing.clone();
            let frozen = Rc::new(RefCell::new(Vec::new()));
            let heard_frozen = frozen.clone();
            let event_problems = Rc::new(RefCell::new(Vec::new()));
            let heard_problems = event_problems.clone();
            let tell = move |data_mod: &str, news: DataModNews, _: &mut App| {
                assert_eq!(data_mod, "notes");
                match news {
                    DataModNews::FailingQueries(failing) => *heard.borrow_mut() = failing,
                    DataModNews::EventProblem(problem) => {
                        heard_problems.borrow_mut().push(problem);
                    }
                    DataModNews::NeverAnswered { version, problem } => {
                        heard_frozen.borrow_mut().push((version, problem));
                    }
                }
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
                frozen,
                event_problems,
            };
            setup.start_version("1", &["list", "count"], &["add"], cx);
            setup.changes.set(0);
            setup
        }

        fn start_version(
            &self,
            version: &str,
            queries: &[&str],
            actions: &[&str],
            cx: &mut TestAppContext,
        ) {
            let names = |names: &[&str]| names.iter().map(|name| name.to_string()).collect();
            let offered = OfferedFunctions {
                queries: names(queries),
                actions: names(actions),
                ..Default::default()
            };
            self.data_mods.update(cx, |data_mods, cx| {
                data_mods.set_offered_functions("notes", version, offered);
                data_mods.set_running("notes", version, true, Box::new(()), cx);
            });
        }

        /// Asks for a request, as the data mod, and returns it if there is one.
        fn next_request(&self, cx: &mut TestAppContext) -> Option<Request> {
            self.next_request_of("1", cx)
        }

        fn next_request_of(&self, version: &str, cx: &mut TestAppContext) -> Option<Request> {
            let given = self.given.clone();
            self.data_mods.update(cx, |data_mods, cx| {
                let give = move |request| given.borrow_mut().push_back(request);
                data_mods.give_next_request("notes", version, Box::new(give), cx);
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
            self.data_mods.update(cx, |data_mods, cx| {
                let reading = data_mods.read_query("notes", query, arguments, drawing, cx);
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
            self.data_mods.update(cx, |data_mods, cx| {
                let when_done = move |result| *heard.borrow_mut() = Some(result);
                data_mods.run_action(data_mod, action, Value::Null, when_done, cx);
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
            data_mods.note_that_facts_were_read("notes", "1");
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
    fn actions_take_turns_and_only_a_first_query_passes(cx: &mut TestAppContext) {
        let setup = Setup::new(cx);
        let drawing = Rc::new(());
        setup.read("list", Value::Null, &drawing, cx);
        let list = setup.next_request(cx).unwrap();
        setup.answer(&list, Ok(json!(1)), cx);

        let done = [(); 2].map(|_| setup.act("notes", "add", cx));
        let first = setup.next_request(cx).unwrap();
        assert_eq!(setup.next_request(cx), None);
        // Someone must wait for this one, so it doesn't wait for the actions.
        setup.read("count", Value::Null, &drawing, cx);
        let count = setup.given.borrow_mut().pop_front().unwrap();
        assert_eq!(count.name, "count");
        assert_eq!(setup.next_request(cx), None);

        setup.answer(&first, Ok(json!("first")), cx);
        assert_eq!(done[0].take(), Some(Ok(json!("first"))));
        let second = setup.given.borrow_mut().pop_front().unwrap();
        assert_eq!(second.kind, RequestKind::Action);
        // `list` would run again after the second action anyway.
        assert_eq!(setup.next_request(cx), None);
        setup.answer(&second, Ok(Value::Null), cx);
        assert_eq!(setup.given.borrow_mut().pop_front().unwrap().name, "list");
    }

    #[gpui::test]
    fn a_new_version_takes_over_without_a_flash(cx: &mut TestAppContext) {
        let setup = Setup::new(cx);
        let drawing = Rc::new(());
        for query in ["list", "count"] {
            setup.read(query, Value::Null, &drawing, cx);
            let request = setup.next_request(cx).unwrap();
            setup.answer(&request, Ok(json!("old")), cx);
        }
        let given = setup.act("notes", "add", cx);
        let waiting = setup.act("notes", "add", cx);
        let old_action = setup.next_request(cx).unwrap();

        // While it starts, the old one still gets everything.
        setup.data_mods.update(cx, |data_mods, _| {
            let offered = OfferedFunctions {
                queries: vec!["list".into()],
                actions: vec!["add".into()],
                ..Default::default()
            };
            data_mods.set_offered_functions("notes", "2", offered);
        });
        assert_eq!(setup.next_request_of("2", cx), None);
        assert_eq!(given.take(), None);
        setup.data_mods.update(cx, |data_mods, cx| {
            data_mods.set_running("notes", "2", true, Box::new(()), cx);
        });
        let error = given.take().unwrap().unwrap_err();
        assert!(error.contains("was reloaded"), "{error}");
        assert_eq!(waiting.take(), None);
        let reading = setup.read("list", Value::Null, &drawing, cx);
        assert_eq!(reading.status, ReadingStatus::Ready);
        assert_eq!(*reading.data, json!("old"));

        // The old one can't get or answer anything any more.
        setup.answer(&old_action, Ok(Value::Null), cx);
        let taken = setup.given.borrow_mut().pop_front().unwrap();
        assert_eq!((taken.name.as_str(), waiting.take()), ("add", None));
        assert_eq!(setup.next_request_of("1", cx), None);
    }

    #[gpui::test]
    fn a_new_version_runs_the_queries_in_use_and_says_what_is_gone(cx: &mut TestAppContext) {
        let setup = Setup::new(cx);
        let drawing = Rc::new(());
        for query in ["list", "count"] {
            setup.read(query, Value::Null, &drawing, cx);
            let request = setup.next_request(cx).unwrap();
            setup.answer(&request, Ok(json!("old")), cx);
        }
        let renamed = setup.act("notes", "add", cx);
        setup.changes.set(0);
        setup.start_version("2", &["list"], &["create"], cx);
        assert_eq!(setup.changes.get(), 1);
        let error = renamed.take().unwrap().unwrap_err();
        assert!(error.contains("It has: create"), "{error}");
        let list = setup.next_request_of("2", cx).unwrap();
        assert_eq!(list.name, "list");
        assert_eq!(setup.next_request_of("2", cx), None);
        setup.answer(&list, Ok(json!("new")), cx);
        let reading = setup.read("list", Value::Null, &drawing, cx);
        assert_eq!(*reading.data, json!("new"));
        setup.data_mods.update(cx, |data_mods, cx| {
            let drawing = Rc::downgrade(&drawing);
            let gone = data_mods.read_query("notes", "count", Value::Null, drawing, cx);
            assert!(gone.unwrap_err().contains("has no query \"count\""));
        });
    }

    #[gpui::test]
    fn a_request_that_is_never_answered_is_told_after_ten_seconds(cx: &mut TestAppContext) {
        let setup = Setup::new(cx);
        let drawing = Rc::new(());
        setup.read("list", Value::Null, &drawing, cx);
        let list = setup.next_request(cx).unwrap();
        cx.executor().advance_clock(Duration::from_secs(9));
        cx.run_until_parked();
        setup.answer(&list, Ok(json!("in time")), cx);

        // Waiting its turn doesn't count.
        let actions = [(); 2].map(|_| setup.act("notes", "add", cx));
        setup.next_request(cx).unwrap();
        cx.executor().advance_clock(Duration::from_secs(9));
        cx.run_until_parked();
        assert!(setup.frozen.borrow().is_empty());
        cx.executor().advance_clock(Duration::from_secs(2));
        cx.run_until_parked();
        let frozen = setup.frozen.take();
        assert_eq!(frozen.len(), 1);
        assert_eq!(&*frozen[0].0, "1");
        assert!(frozen[0].1.starts_with("the action \"add\" didn't answer"));

        let stop = |version: &str, cx: &mut TestAppContext| {
            setup.data_mods.update(cx, |data_mods, cx| {
                data_mods.stop_frozen("notes", version, cx)
            })
        };
        assert_eq!(stop("another", cx), None);
        assert_eq!(stop("1", cx).unwrap(), ["the action \"add\""]);
        assert_eq!(stop("1", cx), None);
        // Also the one that was still waiting.
        for action in actions {
            let error = action.take().unwrap().unwrap_err();
            assert!(error.contains("froze"), "{error}");
        }
        let reading = setup.read("list", Value::Null, &drawing, cx);
        assert_eq!(reading.status, ReadingStatus::Stopped);
        assert_eq!(*reading.data, json!("in time"));
        let late = setup.act("notes", "add", cx).take().unwrap();
        assert!(late.unwrap_err().contains("froze"));
        setup.data_mods.update(cx, |data_mods, cx| {
            data_mods.facts_have_changed(cx);
            data_mods.remove("notes", cx);
        });
        let reading = setup.read("list", Value::Null, &drawing, cx);
        assert_eq!(reading.status, ReadingStatus::Missing);
    }

    /// Starts a version that only hears of tabs.
    fn start_listener(setup: &Setup, version: &str, events: &[&str], cx: &mut TestAppContext) {
        let offered = OfferedFunctions {
            events: events.iter().map(|event| event.to_string()).collect(),
            ..Default::default()
        };
        setup.data_mods.update(cx, |data_mods, cx| {
            data_mods.set_offered_functions("notes", version, offered);
            data_mods.set_running("notes", version, true, Box::new(()), cx);
        });
    }

    fn tell_tab(setup: &Setup, number: usize, cx: &mut TestAppContext) {
        setup.data_mods.update(cx, |data_mods, cx| {
            data_mods.tell_event("tab.onOpen", &json!(number), &Chain::default(), cx);
        });
    }

    #[gpui::test]
    fn events_come_one_at_a_time_in_order_and_a_failure_is_told(cx: &mut TestAppContext) {
        let setup = Setup::new(cx);
        tell_tab(&setup, 0, cx); // Nobody listens yet.
        start_listener(&setup, "2", &["tab.onOpen"], cx);
        for number in 1..=3 {
            tell_tab(&setup, number, cx);
        }
        let may_change = |version: &str, cx: &mut TestAppContext| {
            setup.data_mods.read_with(cx, |data_mods, _| {
                data_mods.what_may_change_things("notes", version).is_some()
            })
        };
        assert!(!may_change("2", cx));
        let first = setup.next_request_of("2", cx).unwrap();
        assert_eq!(first.kind, RequestKind::Event);
        assert_eq!(
            (first.name.as_str(), &first.arguments),
            ("tab.onOpen", &json!(1))
        );
        assert_eq!(setup.next_request_of("2", cx), None);
        assert!(may_change("2", cx) && !may_change("1", cx));
        setup.answer(&first, Err("oh no".into()), cx);
        let problems = setup.event_problems.take();
        assert_eq!(problems, ["it failed to handle tab.onOpen: oh no"]);
        for number in 2..=3 {
            let next = setup.given.borrow_mut().pop_front();
            let next = next.unwrap_or_else(|| setup.next_request_of("2", cx).unwrap());
            assert_eq!(next.arguments, json!(number));
            setup.answer(&next, Ok(Value::Null), cx);
        }
        assert!(!may_change("2", cx));
    }

    #[gpui::test]
    fn events_wait_for_the_next_version_but_not_without_end(cx: &mut TestAppContext) {
        let setup = Setup::new(cx);
        start_listener(&setup, "2", &["tab.onOpen"], cx);
        tell_tab(&setup, 1, cx);
        tell_tab(&setup, 2, cx);
        assert_eq!(setup.next_request_of("2", cx).unwrap().arguments, json!(1));
        // Half of the first one may be done, so it isn't repeated.
        start_listener(&setup, "3", &["tab.onOpen"], cx);
        assert_eq!(setup.next_request_of("3", cx).unwrap().arguments, json!(2));

        setup.data_mods.update(cx, |data_mods, cx| {
            data_mods.stop_frozen("notes", "3", cx).unwrap();
        });
        for number in 0..MOST_WAITING_EVENTS + 2 {
            tell_tab(&setup, number, cx);
        }
        let problems = setup.event_problems.take();
        assert_eq!(problems.len(), 2);
        assert!(
            problems[0].contains("The oldest were dropped"),
            "{problems:?}"
        );
        start_listener(&setup, "4", &["tab.onOpen"], cx);
        let next = setup.next_request_of("4", cx).unwrap();
        assert_eq!(next.arguments, json!(2));
        // This version doesn't want them.
        start_listener(&setup, "5", &[], cx);
        assert_eq!(setup.next_request_of("5", cx), None);
    }

    #[gpui::test]
    fn what_can_not_be_asked_says_why(cx: &mut TestAppContext) {
        let setup = Setup::new(cx);
        setup.data_mods.update(cx, |data_mods, cx| {
            data_mods.set_broken("broken", cx);
            let drawing = Rc::new(());
            let mut read = |data_mod: &str, query: &str| {
                let drawing = Rc::downgrade(&drawing);
                data_mods.read_query(data_mod, query, Value::Null, drawing, cx)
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
