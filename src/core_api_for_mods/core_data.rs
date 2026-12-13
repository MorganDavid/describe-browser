//! `core/data`, which is different for view mods and data mods, and
//! `core/run-data-mod`, which only `start_data_mod.js` uses. These turn calls into
//! requests for the data mods box, and back.

use super::{
    BUSY, Caller, OnlyReads,
    decisions::{NAMES_OF_DECISIONS, TYPES_OF_DECISIONS},
    events::{NAMES_OF_EVENTS, TYPES_OF_EVENTS},
    with_app,
};
use crate::{
    data_mods::{DataMods, OfferedFunctions, ReadingStatus, Request, RequestKind, say_it_froze},
    mod_runtime::CallingMod,
    storage::{Item, Later},
};
use futures::channel::oneshot;
use gpui::{Context, WeakEntity};
use gpui_shell::{
    HostArguments, HostError, HostModule, HostObject, HostResult, HostValue, with_current_app,
};
use serde_json::{Map, Number, Value};
use std::{cell::Cell, rc::Rc, time::Duration};
use uuid::Uuid;

pub(super) const CODE_THAT_STARTS_DATA_MODS: &str = include_str!("start_data_mod.js");

/// Less than a data mod may take to answer, which the data mods box decides.
const LONGEST_WAIT: Duration = Duration::from_secs(9);
const LONGEST_WAIT_FOR_ACTION: Duration = Duration::from_secs(30 * 24 * 60 * 60);

const TYPES_FOR_VIEW_MODS: &str = r#"
  // For view mods only. A data mod can't use another data mod.

  /** The browser lists every installed data mod here, in `data-mods.d.ts`. */
  export interface InstalledDataMods {}

  type FunctionsOf<Name extends keyof InstalledDataMods, Group extends "queries" | "actions"> =
    InstalledDataMods[Name] extends { [Key in Group]: infer Functions } ? Functions : {};
  type ArgumentsOf<Called> = Called extends (...given: infer Given) => any ? Given : never;
  type ResultOf<Called> = Called extends (...given: any) => infer Result ? Awaited<Result> : never;

  /** What is known now about the result of a query. */
  export interface DataModReading<Data = any> {
    /**
     * - `loading`: there is no result yet. Your view draws again when it comes.
     * - `ready`: `data` is the result.
     * - `missing`: no data mod with this name is installed.
     * - `error`: it failed, and `error` says why.
     */
    readonly status: "loading" | "ready" | "missing" | "error";
    /** The latest result that worked, or `null` if there never was one. */
    readonly data: Data | null;
    /** Only there if the status is `error`. */
    readonly error?: string;
  }

  /**
   * Reads a query of a data mod, while drawing. It never waits, and your view
   * draws again by itself when the result changes.
   */
  export function readFromDataMod<
    Name extends keyof InstalledDataMods,
    Query extends keyof FunctionsOf<Name, "queries">,
  >(
    dataMod: Name,
    query: Query,
    ...queryArguments: ArgumentsOf<FunctionsOf<Name, "queries">[Query]>
  ): DataModReading<ResultOf<FunctionsOf<Name, "queries">[Query]>>;
  /**
   * Asks a data mod for a change, in clicks and other events. The promise has what
   * the action returned, and fails if the action does.
   */
  export function runDataModAction<
    Name extends keyof InstalledDataMods,
    Action extends keyof FunctionsOf<Name, "actions">,
  >(
    dataMod: Name,
    action: Action,
    ...actionArguments: ArgumentsOf<FunctionsOf<Name, "actions">[Action]>
  ): Promise<ResultOf<FunctionsOf<Name, "actions">[Action]>>;
"#;

const TYPES_FOR_DATA_MODS: &str = r#"
  // For data mods only.

  /**
   * What a data mod exports. Put this above it, so that `check` finds mistakes:
   * `/** @satisfies {import("core/data").DataMod} *\/`
   */
  export interface DataMod {
    /** Views read these. They run again by themselves, and must not change anything. */
    queries?: { [name: string]: (queryArguments: any) => any };
    /** Views ask for these. They run one at a time, and may change things. */
    actions?: { [name: string]: (actionArguments: any) => any };
    /**
     * Run when something happens, one at a time and between actions. They may change
     * things too. Every data mod that lists an event gets it, in no promised order.
     */
    events?: Events;
    /** What the browser asks before it goes on. Only for that: to hear what happened, use events. */
    decisions?: Decisions;
    /**
     * What this adds to the menu bar, under "Mods". Each name runs one of the `actions`,
     * without arguments: `{ "Export History": "exportToFile" }`
     */
    menuItems?: { [name: string]: string };
  }

  /**
   * Saves one object, or several at once. Several are all saved, or none of them.
   * Only in actions and events. `await` it, or you won't hear that it failed.
   *
   * Without an `id` it is new, and what you get back has one. With an `id` it
   * replaces what was saved, so include the fields that stay the same.
   */
  export function saveItem<Item extends object>(items: Item[]): Promise<(Item & { id: string })[]>;
  export function saveItem<Item extends object>(item: Item): Promise<Item & { id: string }>;
  /** What was saved with this `id`, or `null` if there is nothing. */
  export function getItem(id: string): Promise<any>;
  /** Everything this data mod saved, in the order it was first saved. At most 10,000. */
  export function getAllItems(): Promise<any[]>;
  /** Deletes one item, or several at once. Only in actions and events. One that has gone is fine. */
  export function deleteItem(id: string | string[]): Promise<void>;
  /**
   * Waits this many milliseconds, at most 9,000. `await` it. An action or event gets 10
   * seconds in total, and the others wait for it meanwhile.
   */
  export function wait(milliseconds: number): Promise<void>;
  /**
   * Runs one of this data mod's own actions after this many milliseconds, at most 30 days.
   * Only in actions and events. Asking again for the same action with the same arguments only
   * moves it. It is forgotten when the browser quits, so ask in `browser.onStart` too.
   *
   * To repeat something, let the action ask for itself first, at least a minute later.
   */
  export function runActionLater(milliseconds: number, action: string, actionArguments?: object): void;
  /** A new GUID, for something inside an item. Don't sort by it. */
  export function newId(): string;
"#;

/// For view mods.
pub(super) fn make_core_data_for_view_mods(caller: &Caller) -> HostModule {
    add_functions_for_view_mods(new_core_data(), caller).declarations(TYPES_FOR_VIEW_MODS)
}

/// For data mods.
pub(super) fn make_core_data_for_data_mods(caller: &Caller) -> HostModule {
    add_functions_for_data_mods(new_core_data(), caller).declarations(format!(
        "{TYPES_FOR_DATA_MODS}{TYPES_OF_EVENTS}{TYPES_OF_DECISIONS}"
    ))
}

/// Editors and `check` have one file of types for all mods, so it has both.
pub(super) fn make_core_data_for_types(caller: &Caller) -> HostModule {
    let module = add_functions_for_view_mods(new_core_data(), caller);
    add_functions_for_data_mods(module, caller).declarations(format!(
        "{TYPES_FOR_VIEW_MODS}{TYPES_FOR_DATA_MODS}{TYPES_OF_EVENTS}{TYPES_OF_DECISIONS}"
    ))
}

fn new_core_data() -> HostModule {
    HostModule::new("core/data")
}

fn add_functions_for_view_mods(module: HostModule, caller: &Caller) -> HostModule {
    module
        .function("readFromDataMod", {
            let caller = caller.clone();
            move |arguments| read_from_data_mod(&caller, arguments)
        })
        .async_function("runDataModAction", {
            let caller = caller.clone();
            move |arguments| {
                let answer = run_data_mod_action(&caller, arguments)?;
                Ok(async move {
                    // It is dropped without an answer only if the browser is closing.
                    let answer = answer.await;
                    let answer = answer.map_err(|_| HostError::new("the browser is closing"))?;
                    answer.map(to_host_value).map_err(HostError::new)
                })
            }
        })
}

fn add_functions_for_data_mods(module: HostModule, caller: &Caller) -> HostModule {
    module
        .function("newId", |_| Ok(Uuid::now_v7().to_string().into()))
        .function("runActionLater", {
            let caller = caller.clone();
            move |arguments| {
                const NAME: &str = "runActionLater";
                let after = arguments.number(0)?;
                if !(0. ..=LONGEST_WAIT_FOR_ACTION.as_millis() as f64).contains(&after) {
                    return Err(HostError::new(format!(
                        "{NAME}() takes a number of milliseconds first, from 0 to {}, but got \
                         {after}",
                        LONGEST_WAIT_FOR_ACTION.as_millis()
                    )));
                }
                let action = arguments.string(1)?;
                let given = read_optional_arguments(NAME, arguments)?;
                caller.refuse_while_only_reading(NAME)?;
                let cause = caller.find_cause(NAME)?;
                let after = Duration::from_secs_f64(after / 1000.);
                with_data_mods(&caller.data_mods, |data_mods, cx| {
                    let (id, chain) = (&caller.calling_mod.id, cause.chain().clone());
                    data_mods.run_action_later(id, action, given, after, chain, cx)
                })?
                .map_err(HostError::new)?;
                Ok(HostValue::Null)
            }
        })
        .async_function("wait", |arguments| {
            let time = read_waiting_time(arguments.number(0)?)?;
            let waited = with_current_app(|cx| cx.background_executor().timer(time));
            let waited = waited.ok_or_else(|| HostError::new(BUSY))?;
            Ok(async move {
                waited.await;
                Ok(HostValue::Null)
            })
        })
        .async_function("saveItem", {
            let caller = caller.clone();
            move |arguments| {
                caller.refuse_outside_actions("saveItem")?;
                let (items, is_list) = read_one_or_several(arguments, read_item_to_save)?;
                let saved = caller.storage.save_items(&caller.calling_mod.id, items);
                Ok(async move {
                    let saved = wait_for_storage(saved).await?.into_iter();
                    let mut saved = saved.map(plain_item);
                    Ok(match is_list {
                        true => HostValue::Array(saved.collect()),
                        false => saved.next().unwrap_or(HostValue::Null),
                    })
                })
            }
        })
        .async_function("deleteItem", {
            let caller = caller.clone();
            move |arguments| {
                caller.refuse_outside_actions("deleteItem")?;
                let (ids, _) = read_one_or_several(arguments, read_item_id)?;
                let deleted = caller.storage.delete_items(&caller.calling_mod.id, ids);
                Ok(async move {
                    wait_for_storage(deleted).await?;
                    Ok(HostValue::Null)
                })
            }
        })
        .async_function("getItem", {
            let caller = caller.clone();
            move |arguments| {
                let id = read_item_id(arguments.value(0)?)?;
                let found = caller.storage.get_item(&caller.calling_mod.id, id);
                Ok(async move {
                    let found = wait_for_storage(found).await?;
                    Ok(found.map_or(HostValue::Null, plain_item))
                })
            }
        })
        .async_function("getAllItems", {
            let caller = caller.clone();
            move |_| {
                let items = caller.storage.get_all_items(&caller.calling_mod.id);
                Ok(async move {
                    let items = wait_for_storage(items).await?.into_iter();
                    Ok(HostValue::Array(items.map(plain_item).collect()))
                })
            }
        })
}

impl Caller {
    fn refuse_outside_actions(&self, function: &str) -> Result<(), HostError> {
        self.refuse_while_only_reading(function)?;
        let (id, version) = (&self.calling_mod.id, self.calling_mod.version());
        let may_change_things = with_data_mods(&self.data_mods, |data_mods, _| {
            data_mods.what_may_change_things(id, version).is_some()
        })?;
        if may_change_things {
            return Ok(());
        }
        Err(HostError::new(format!(
            "{function}() works only until an action or event has finished. Call it in one, and \
             `await` everything that it does"
        )))
    }
}

fn read_waiting_time(milliseconds: f64) -> Result<Duration, HostError> {
    if (0. ..=LONGEST_WAIT.as_millis() as f64).contains(&milliseconds) {
        return Ok(Duration::from_secs_f64(milliseconds / 1000.));
    }
    Err(HostError::new(format!(
        "wait() takes a number of milliseconds, from 0 to {}, but got {milliseconds}. An action \
         or event that takes longer than 10 seconds is stopped",
        LONGEST_WAIT.as_millis()
    )))
}

async fn wait_for_storage<Output>(later: Later<Output>) -> Result<Output, HostError> {
    let answer = later.await;
    let answer = answer.map_err(|_| HostError::new("the browser is closing"))?;
    answer.map_err(HostError::new)
}

/// Reads the first argument. Also returns whether it was a list.
fn read_one_or_several<Output>(
    arguments: &HostArguments,
    read: impl Fn(&HostValue) -> Result<Output, HostError>,
) -> Result<(Vec<Output>, bool), HostError> {
    match arguments.value(0)? {
        HostValue::Array(several) => {
            let several: Result<_, _> = several.iter().map(read).collect();
            Ok((several?, true))
        }
        one => Ok((vec![read(one)?], false)),
    }
}

fn read_item_to_save(item: &HostValue) -> Result<(Option<Uuid>, Map<String, Value>), HostError> {
    let Value::Object(mut fields) = to_json(item) else {
        return Err(HostError::new(format!(
            "an item must be an object, such as {{ title: \"GitHub\" }}, but got {}",
            item.describe()
        )));
    };
    let id = match fields.remove("id") {
        None => None,
        Some(Value::String(id)) => Some(understand_item_id(&id)?),
        // Saving it as a new one would be a copy that nobody asked for.
        Some(other) => {
            return Err(HostError::new(format!(
                "the `id` of an item is {other}. Use the one that saveItem() returned, or leave \
                 `id` out for a new item"
            )));
        }
    };
    Ok((id, fields))
}

fn read_item_id(id: &HostValue) -> Result<Uuid, HostError> {
    let text = id.as_str().ok_or_else(|| {
        HostError::new(format!(
            "the `id` of an item is text, but got {}",
            id.describe()
        ))
    })?;
    understand_item_id(text)
}

fn understand_item_id(text: &str) -> Result<Uuid, HostError> {
    Uuid::parse_str(text).map_err(|_| {
        HostError::new(format!(
            "the `id` of an item is the GUID that saveItem() returned, but got {text:?}"
        ))
    })
}

fn plain_item(item: Item) -> HostValue {
    let mut fields = item.fields;
    fields.insert("id".into(), item.id.to_string().into());
    to_host_value(Value::Object(fields))
}

fn read_from_data_mod(caller: &Caller, arguments: &HostArguments) -> HostResult {
    let Some(drawing) = caller.calling_mod.current_drawing() else {
        return Err(HostError::new(
            "readFromDataMod() works only while drawing. Call it in render(), and keep what you \
             need from it on `this`.",
        ));
    };
    let (data_mod, query) = (arguments.string(0)?, arguments.string(1)?);
    let given = read_optional_arguments("readFromDataMod", arguments)?;
    let reading = with_data_mods(&caller.data_mods, |data_mods, cx| {
        data_mods.read_query(data_mod, query, given, drawing, cx)
    })??;
    if reading.status == ReadingStatus::Stopped {
        // So that the window says it, whatever the mod draws.
        caller
            .calling_mod
            .note_problem_while_drawing(say_it_froze(data_mod));
    }
    let status = match reading.status {
        ReadingStatus::Loading => "loading",
        ReadingStatus::Ready => "ready",
        ReadingStatus::Missing => "missing",
        ReadingStatus::Error | ReadingStatus::Stopped => "error",
    };
    let plain = HostObject::new()
        .field("status", status)
        .field("data", to_host_value(&*reading.data));
    Ok(match reading.error {
        Some(error) => plain.field("error", error),
        None => plain,
    }
    .into())
}

type Answer = oneshot::Receiver<Result<Value, String>>;

fn run_data_mod_action(caller: &Caller, arguments: &HostArguments) -> Result<Answer, HostError> {
    caller.refuse_while_only_reading("runDataModAction")?;
    let (data_mod, action) = (arguments.string(0)?, arguments.string(1)?);
    let given = read_optional_arguments("runDataModAction", arguments)?;
    let (sender, answer) = oneshot::channel();
    let calling_mod = caller.calling_mod.clone();
    let when_done = move |result: Result<Value, String>| {
        // Nothing else would say so if the view doesn't catch it.
        if let Err(error) = &result {
            calling_mod.report_failure(error.clone());
        }
        // Fails if the view has gone, and then nobody is waiting.
        sender.send(result).ok();
    };
    with_data_mods(&caller.data_mods, |data_mods, cx| {
        data_mods.run_action(data_mod, action, given, when_done, cx);
    })?;
    Ok(answer)
}

/// The functions that hand a data mod its requests. `only_reads_in` belongs to
/// this data mod, and says whether one of its queries or decisions runs.
pub(super) fn make_run_data_mod(
    calling_mod: &CallingMod,
    data_mods: &WeakEntity<DataMods>,
    only_reads_in: &Rc<Cell<Option<OnlyReads>>>,
) -> HostModule {
    let (id, version) = (calling_mod.id.clone(), calling_mod.version().clone());
    HostModule::new("core/run-data-mod")
        .function("getNamesOfEvents", |_| Ok(NAMES_OF_EVENTS.to_vec().into()))
        .function("getNamesOfDecisions", |_| {
            Ok(NAMES_OF_DECISIONS.to_vec().into())
        })
        .function("offerFunctions", {
            let (id, version) = (id.clone(), version.clone());
            let data_mods = data_mods.clone();
            move |arguments| {
                let offered = OfferedFunctions {
                    queries: read_names(arguments.value(0)?),
                    actions: read_names(arguments.value(1)?),
                    events: read_names(arguments.value(2)?),
                    decisions: read_names(arguments.value(3)?),
                    menu_items: {
                        let names = read_names(arguments.value(4)?).into_iter();
                        names.zip(read_names(arguments.value(5)?)).collect()
                    },
                };
                with_data_mods(&data_mods, |data_mods, _| {
                    data_mods.set_offered_functions(&id, &version, offered);
                })?;
                Ok(HostValue::Null)
            }
        })
        .async_function("waitForRequest", {
            let (id, data_mods) = (id.clone(), data_mods.clone());
            let only_reads_in = only_reads_in.clone();
            move |_| {
                let (sender, request) = oneshot::channel();
                let give = Box::new(move |request| {
                    sender.send(request).ok();
                });
                let (id, version) = (id.clone(), version.clone());
                let data_mods = data_mods.clone();
                let only_reads_in = only_reads_in.clone();
                with_app(|cx| {
                    // Once the code that runs now is done. It may be about to answer a
                    // request, which decides what is next.
                    cx.defer(move |cx| {
                        // One that was stopped didn't get to say that it ended.
                        only_reads_in.set(None);
                        let Some(data_mods) = data_mods.upgrade() else {
                            return;
                        };
                        data_mods.update(cx, |data_mods, cx| {
                            data_mods.give_next_request(&id, &version, give, cx);
                        });
                    });
                    Ok(HostValue::Null)
                })?;
                Ok(async move {
                    let request = request.await;
                    let request = request.map_err(|_| HostError::new("the data mod has stopped"));
                    request.map(plain_request)
                })
            }
        })
        .function("setWhatOnlyReads", {
            let only_reads_in = only_reads_in.clone();
            move |arguments| {
                only_reads_in.set(match arguments.value(0)?.as_str() {
                    Some("queries") => Some(OnlyReads::Query),
                    Some("decisions") => Some(OnlyReads::Decision),
                    _ => None,
                });
                Ok(HostValue::Null)
            }
        })
        .function("answerWithResult", {
            let (id, data_mods) = (id.clone(), data_mods.clone());
            move |arguments| {
                let request = read_request_id(arguments)?;
                let result = to_json(arguments.value(1)?);
                with_data_mods(&data_mods, |data_mods, cx| {
                    data_mods.answer_request(&id, request, Ok(result), cx);
                })?;
                Ok(HostValue::Null)
            }
        })
        .function("answerWithError", {
            let (calling_mod, data_mods) = (calling_mod.clone(), data_mods.clone());
            move |arguments| {
                let request = read_request_id(arguments)?;
                let error = calling_mod.use_original_file_names(arguments.string(1)?);
                with_data_mods(&data_mods, |data_mods, cx| {
                    data_mods.answer_request(&id, request, Err(error), cx);
                })?;
                Ok(HostValue::Null)
            }
        })
}

pub(super) fn with_data_mods<Output>(
    data_mods: &WeakEntity<DataMods>,
    act: impl FnOnce(&mut DataMods, &mut Context<DataMods>) -> Output,
) -> Result<Output, HostError> {
    let output = with_current_app(|cx| data_mods.update(cx, act));
    let output = output.ok_or_else(|| HostError::new(BUSY))?;
    output.map_err(|_| HostError::new("the browser is closing"))
}

fn plain_request(request: Request) -> HostValue {
    // As a data mod exports them.
    let group = match request.kind {
        RequestKind::Query => "queries",
        RequestKind::Action => "actions",
        RequestKind::Event => "events",
        RequestKind::Decision => "decisions",
    };
    HostObject::new()
        .field("id", request.id.to_string())
        .field("group", group)
        .field("name", request.name)
        .field("arguments", to_host_value(request.arguments))
        .into()
}

fn read_request_id(arguments: &HostArguments) -> Result<Uuid, HostError> {
    let id = Uuid::parse_str(arguments.string(0)?);
    id.map_err(|_| HostError::new("not the ID of a request"))
}

fn read_names(names: &HostValue) -> Vec<String> {
    let names = names.as_array().unwrap_or_default().iter();
    names
        .filter_map(|name| name.as_str().map(Into::into))
        .collect()
}

/// The third argument, which is one object with a name for each value.
fn read_optional_arguments(function: &str, arguments: &HostArguments) -> Result<Value, HostError> {
    match arguments.get(2) {
        None | Some(HostValue::Null) => Ok(Value::Null),
        Some(given @ HostValue::Object(_)) => Ok(to_json(given)),
        Some(other) => Err(HostError::new(format!(
            "{function}() takes the arguments as one object, such as {{ id }}, but got {}",
            other.describe()
        ))),
    }
}

/// The data mods box knows only JSON. Like `JSON.stringify`, this has no `NaN`.
pub(super) fn to_json(value: &HostValue) -> Value {
    /// Above this, not every whole number is different in JavaScript.
    const LARGEST_EXACT: f64 = 9_007_199_254_740_992.;
    match value {
        HostValue::Null => Value::Null,
        HostValue::Bool(value) => Value::Bool(*value),
        HostValue::Number(number) if number.fract() == 0. && number.abs() <= LARGEST_EXACT => {
            Value::Number((*number as i64).into())
        }
        HostValue::Number(number) => Number::from_f64(*number).map_or(Value::Null, Value::Number),
        HostValue::Str(text) => Value::String(text.clone()),
        HostValue::Array(items) => items.iter().map(to_json).collect(),
        HostValue::Object(fields) => {
            let fields = fields.iter();
            Value::Object(
                fields
                    .map(|(name, value)| (name.clone(), to_json(value)))
                    .collect(),
            )
        }
    }
}

fn to_host_value(value: impl std::borrow::Borrow<Value>) -> HostValue {
    match value.borrow() {
        Value::Null => HostValue::Null,
        Value::Bool(value) => HostValue::Bool(*value),
        // It came from JavaScript, so it fits.
        Value::Number(number) => number.as_f64().map_or(HostValue::Null, HostValue::Number),
        Value::String(text) => HostValue::Str(text.clone()),
        Value::Array(items) => HostValue::Array(items.iter().map(to_host_value).collect()),
        Value::Object(fields) => {
            let fields = fields.iter();
            HostValue::Object(
                fields
                    .map(|(name, value)| (name.clone(), to_host_value(value)))
                    .collect(),
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_data_survives_the_way_there_and_back() {
        let value = HostValue::from(
            HostObject::new()
                .field("whole", 3.)
                .field("part", -0.5)
                .field("list", vec![HostValue::Null, true.into(), "text".into()])
                .field("inner", HostObject::new().field("name", "value")),
        );
        let json = to_json(&value);
        assert_eq!(json["whole"].to_string(), "3");
        assert_eq!(to_host_value(json), value);
        assert_eq!(to_json(&f64::NAN.into()), Value::Null);
        assert_eq!(to_host_value(to_json(&1e300.into())), 1e300.into());
    }
}
