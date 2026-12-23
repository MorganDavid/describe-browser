//! What a view mod can do when asked, such as by a shortcut. Rust can't call its
//! functions, so the code in `start_view_mod.js` waits for the next request.

use super::CallingMod;
use crate::actions::OfferedAction;
use futures::channel::oneshot;
use gpui_shell::{HostArguments, HostError, HostModule, HostObject, HostValue};
use serde_json::Value;
use std::{
    cell::RefCell,
    collections::{BTreeMap, VecDeque},
    rc::Rc,
};

/// `Err` says why it didn't work.
pub type WhenDone = Box<dyn FnOnce(Result<(), String>)>;

/// The actions of one loading of a view mod. When this is dropped, the mod has stopped,
/// and so has whatever it was doing.
#[derive(Default)]
pub(super) struct ActionsOfView(RefCell<Requests>);

#[derive(Default)]
struct Requests {
    offered: Vec<OfferedAction>,
    last_id: u64,
    /// Not given to the mod yet, oldest first.
    waiting: VecDeque<Request>,
    /// Set while the mod waits for a request.
    give: Option<oneshot::Sender<Request>>,
    /// Those that the mod hasn't answered, by their ID.
    unanswered: BTreeMap<String, WhenDone>,
}

struct Request {
    id: String,
    name: String,
    /// As JSON.
    arguments: String,
}

impl ActionsOfView {
    pub fn offered(&self) -> Vec<OfferedAction> {
        self.0.borrow().offered.clone()
    }

    /// `arguments` is `Null` for none.
    pub fn run(&self, action: &str, arguments: Value, when_done: WhenDone) {
        let mut requests = self.0.borrow_mut();
        let Requests { offered, .. } = &*requests;
        if !offered.iter().any(|offered| offered.name == action) {
            drop(requests);
            return when_done(Err("the mod has no such action".into()));
        }
        requests.last_id += 1;
        let id = requests.last_id.to_string();
        requests.unanswered.insert(id.clone(), when_done);
        requests.waiting.push_back(Request {
            id,
            name: action.into(),
            arguments: arguments.to_string(),
        });
        requests.give_next();
    }

    fn answer(&self, id: &str, answer: Result<(), String>) {
        let when_done = self.0.borrow_mut().unanswered.remove(id);
        if let Some(when_done) = when_done {
            when_done(answer);
        }
    }

    /// The other side of `start_view_mod.js`.
    pub fn make_module_for(self: &Rc<Self>, calling_mod: &CallingMod) -> HostModule {
        // Weak, because the mod keeps its functions.
        let this = Rc::downgrade(self);
        let find = move || {
            let this = this.upgrade();
            this.ok_or_else(|| HostError::new("the mod has stopped"))
        };
        let calling_mod = calling_mod.clone();
        HostModule::new("core/run-view-mod")
            .function("offerActions", {
                let find = find.clone();
                move |arguments| {
                    let need_arguments = read_names(arguments, 1)?;
                    let names = read_names(arguments, 0)?.into_iter();
                    let offered = names.map(|name| OfferedAction {
                        needs_arguments: need_arguments.contains(&name),
                        name,
                    });
                    find()?.0.borrow_mut().offered = offered.collect();
                    Ok(HostValue::Null)
                }
            })
            .async_function("waitForRequest", {
                let find = find.clone();
                move |_| {
                    let (sender, request) = oneshot::channel();
                    let this = find()?;
                    let mut requests = this.0.borrow_mut();
                    requests.give = Some(sender);
                    requests.give_next();
                    Ok(async move {
                        let request = request.await;
                        let request = request.map_err(|_| HostError::new("the mod has stopped"))?;
                        Ok(HostObject::new()
                            .field("id", request.id)
                            .field("name", request.name)
                            .field("arguments", request.arguments)
                            .into())
                    })
                }
            })
            .function("answerWithResult", {
                let find = find.clone();
                move |arguments| {
                    find()?.answer(arguments.string(0)?, Ok(()));
                    Ok(HostValue::Null)
                }
            })
            .function("answerWithError", move |arguments| {
                let error = calling_mod.use_original_file_names(arguments.string(1)?);
                find()?.answer(arguments.string(0)?, Err(error));
                Ok(HostValue::Null)
            })
    }
}

impl Requests {
    fn give_next(&mut self) {
        if !self.waiting.is_empty()
            && let Some(give) = self.give.take()
            && let Some(request) = self.waiting.pop_front()
            && let Err(request) = give.send(request)
        {
            self.waiting.push_front(request);
        }
    }
}

fn read_names(arguments: &HostArguments, index: usize) -> Result<Vec<String>, HostError> {
    let names = arguments.value(index)?.as_array().unwrap_or_default();
    let names = names.iter().filter_map(|name| name.as_str());
    Ok(names.map(Into::into).collect())
}
