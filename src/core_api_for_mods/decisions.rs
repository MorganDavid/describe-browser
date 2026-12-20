//! What data mods can decide: the names of the questions, their types, the plain data
//! that comes with each, and which answers are allowed. See
//! plans/12-hooks-plan.md#all-decisions.

use super::{SCHEMES_OF_PAGES, core_data::to_json, is_address_of_page, plain_tab};
use crate::{
    browser::{Browser, Decider, LaterDecision, LinkDecision, LinkPlace, LinkPress},
    data_mods::DataMods,
    downloads::{Downloads, FileToPlace, PlaceDecider, WhereToSave},
    tabs::{Tab, TabId},
};
use futures::channel::oneshot;
use gpui::{App, Modifiers, MouseButton, WeakEntity};
use gpui_shell::{HostObject, HostValue};
use serde_json::Value;
use std::{cell::Cell, path::PathBuf, rc::Rc};

/// A data mod that lists any other name is refused. Keep this in step with
/// [`TYPES_OF_DECISIONS`].
pub(super) const NAMES_OF_DECISIONS: [&str; 3] = [LINK_PRESSED, TAB_CLOSING, DOWNLOAD_STARTING];
const LINK_PRESSED: &str = "link.onPressDecision";
const TAB_CLOSING: &str = "tab.onCloseDecision";
const DOWNLOAD_STARTING: &str = "download.onStartDecision";

/// Without a catch-all, so that `check` finds misspelled names and wrong answers.
pub(super) const TYPES_OF_DECISIONS: &str = include_str!("../../types/core-data-decisions.d.ts");

/// Asks data mods.
#[derive(Clone)]
pub(super) struct DataModsDecide {
    pub browser: WeakEntity<Browser>,
    pub downloads: WeakEntity<Downloads>,
    pub data_mods: WeakEntity<DataMods>,
}

impl Decider for DataModsDecide {
    fn decide_where_link_opens(
        &self,
        tab: TabId,
        press: &LinkPress,
        cx: &mut App,
    ) -> Option<LaterDecision<LinkDecision>> {
        if !is_address_of_page(&press.url) {
            // Such as `mailto:`. No mod could send it anywhere else.
            return None;
        }
        let question = describe_link_press(tab, press).into();
        let understand = |answer: &Value, _: &App| understand_link_decision(answer);
        self.ask(LINK_PRESSED, &question, understand, cx)
    }

    fn decide_next_tab(&self, closing: &Tab, cx: &mut App) -> Option<LaterDecision<TabId>> {
        let question = HostObject::new().field("closingTab", plain_tab(closing));
        let browser = self.browser.clone();
        let understand = move |answer: &Value, cx: &App| {
            let tab = answer.as_str().and_then(TabId::from_text);
            let browser = browser.upgrade();
            tab.filter(|tab| {
                let is_open = |browser: &Browser| browser.read_tab_store().tab(*tab).is_some();
                browser.is_some_and(|browser| is_open(browser.read(cx)))
            })
            .ok_or_else(|| {
                format!("it must return the `id` of another open tab, or nothing, but got {answer}")
            })
        };
        self.ask(TAB_CLOSING, &question.into(), understand, cx)
    }
}

impl PlaceDecider for DataModsDecide {
    fn decide_where_to_save(
        &self,
        file: &FileToPlace,
        cx: &mut App,
    ) -> Option<LaterDecision<WhereToSave>> {
        let question = HostObject::new()
            .field("tabId", file.tab.to_string())
            .field("url", file.url.as_str())
            .field("fileName", file.file_name.as_str())
            .field("bytes", file.bytes.map(|bytes| bytes as f64));
        let downloads = self.downloads.clone();
        let understand = move |answer: &Value, cx: &App| {
            let downloads = downloads.upgrade().ok_or("the browser is closing")?;
            let check_folder = |folder: &str| downloads.read(cx).check_folder(folder);
            understand_place_of_download(answer, check_folder)
        };
        self.ask(DOWNLOAD_STARTING, &question.into(), understand, cx)
    }
}

impl DataModsDecide {
    /// `understand` says what is wrong with an answer that isn't allowed.
    fn ask<Decision: 'static>(
        &self,
        name: &str,
        question: &HostValue,
        understand: impl Fn(&Value, &App) -> Result<Decision, String> + 'static,
        cx: &mut App,
    ) -> Option<LaterDecision<Decision>> {
        let (sender, decided) = oneshot::channel();
        let sender = Rc::new(Cell::new(Some(sender)));
        let understand_and_send = move |answer: &Value, cx: &App| {
            let decision = understand(answer, cx)?;
            let sender = sender.clone();
            let send: Box<dyn FnOnce()> = Box::new(move || {
                if let Some(sender) = sender.take() {
                    sender.send(decision).ok();
                }
            });
            Ok(send)
        };
        let asked = self.data_mods.update(cx, |data_mods, cx| {
            data_mods.ask_for_decision(name, &to_json(question), understand_and_send, cx)
        });
        asked.is_ok_and(|asked| asked).then_some(decided)
    }
}

/// The fields that the question and the event share, without where it opens. `defaultWhere`
/// is where the website meant it to open.
pub(super) fn describe_link_press(tab: TabId, press: &LinkPress) -> HostObject {
    let Modifiers {
        control,
        alt,
        shift,
        platform,
        function: _,
    } = press.modifiers;
    let keys = [
        ("cmd", platform),
        ("shift", shift),
        ("alt", alt),
        ("ctrl", control),
    ];
    let pressed = keys.into_iter().filter(|(_, is_pressed)| *is_pressed);
    let pressed: Vec<HostValue> = pressed.map(|(name, _)| name.into()).collect();
    HostObject::new()
        .field("tabId", tab.to_string())
        .field("url", press.url.as_str())
        .field("modifiers", HostValue::Array(pressed))
        .field(
            "mouseButton",
            match press.mouse_button {
                Some(MouseButton::Middle) => "middle",
                // Enter counts as a click with the left button, like for websites.
                _ => "left",
            },
        )
        .field("defaultWhere", plain_place(press.default_place()))
}

pub(super) fn plain_place(place: LinkPlace) -> &'static str {
    match place {
        LinkPlace::Here => "here",
        LinkPlace::NewTab => "newTab",
        LinkPlace::BackgroundTab => "backgroundTab",
    }
}

fn understand_link_decision(answer: &Value) -> Result<LinkDecision, String> {
    let refuse = |problem: &str| {
        Err(format!(
            "it must return {{ where: \"here\" | \"newTab\" | \"backgroundTab\", url }}, with \
             newHiddenTabKind and newTabIsLeftOutOfTabLists if it is a new tab, or \
             {{ where: \"nowhere\" }}, or nothing. {problem}, but got {answer}"
        ))
    };
    let place = match answer.get("where").and_then(Value::as_str) {
        Some("nowhere") => return Ok(LinkDecision::Nowhere),
        Some("here") => LinkPlace::Here,
        Some("newTab") => LinkPlace::NewTab,
        Some("backgroundTab") => LinkPlace::BackgroundTab,
        _ => return refuse("`where` must be one of those"),
    };
    let new_hidden_tab_kind = match answer.get("newHiddenTabKind") {
        None | Some(Value::Null) => None,
        Some(Value::String(kind)) => Some(kind.clone()),
        Some(_) => return refuse("`newHiddenTabKind` must be text"),
    };
    let new_tab_is_left_out_of_tab_lists = match answer.get("newTabIsLeftOutOfTabLists") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(is_left_out)) => *is_left_out,
        Some(_) => return refuse("`newTabIsLeftOutOfTabLists` must be true or false"),
    };
    let is_about_a_new_tab = new_hidden_tab_kind.is_some() || new_tab_is_left_out_of_tab_lists;
    if place == LinkPlace::Here && is_about_a_new_tab {
        return refuse(
            "`newHiddenTabKind` and `newTabIsLeftOutOfTabLists` are about the tab that a link \
             opens, so they don't go with `where: \"here\"`",
        );
    }
    match answer.get("url").and_then(Value::as_str) {
        Some(url) if is_address_of_page(url) => Ok(LinkDecision::Open {
            place,
            url: url.into(),
            new_hidden_tab_kind,
            new_tab_is_left_out_of_tab_lists,
        }),
        _ => refuse(&format!(
            "`url` must be a full address that starts with one of {}",
            SCHEMES_OF_PAGES
                .map(|scheme| format!("{scheme}:"))
                .join(", ")
        )),
    }
}

fn understand_place_of_download(
    answer: &Value,
    check_folder: impl Fn(&str) -> Result<PathBuf, String>,
) -> Result<WhereToSave, String> {
    let folder = answer.get("folder").and_then(Value::as_str);
    match (answer.get("where").and_then(Value::as_str), folder) {
        (Some("ask"), _) => Ok(WhereToSave::Ask),
        (Some("nowhere"), _) => Ok(WhereToSave::Nowhere),
        (Some("folder"), Some(folder)) => check_folder(folder).map(WhereToSave::Folder),
        _ => Err(format!(
            "it must return {{ where: \"ask\" }}, {{ where: \"folder\", folder }} or \
             {{ where: \"nowhere\" }}, or nothing, but got {answer}"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn every_decision_has_a_type() {
        let declared = TYPES_OF_DECISIONS.lines().filter_map(|line| {
            let name = line.trim().strip_prefix('"')?;
            name.split_once("\"?(").map(|(name, _)| name)
        });
        assert_eq!(declared.collect::<Vec<_>>(), NAMES_OF_DECISIONS);
    }

    #[test]
    fn only_allowed_answers_about_downloads_are_understood() {
        let understand = |answer: Value| {
            understand_place_of_download(&answer, |folder| match folder {
                "/no" => Err("not there".into()),
                folder => Ok(folder.into()),
            })
        };
        assert_eq!(understand(json!({ "where": "ask" })), Ok(WhereToSave::Ask));
        assert_eq!(
            understand(json!({ "where": "nowhere" })),
            Ok(WhereToSave::Nowhere)
        );
        assert_eq!(
            understand(json!({ "where": "folder", "folder": "/yes" })),
            Ok(WhereToSave::Folder("/yes".into()))
        );
        for wrong in [
            json!("ask"),
            json!({ "where": "folder" }),
            json!({ "where": "elsewhere", "folder": "/yes" }),
            json!({ "folder": "/yes" }),
            json!({ "where": "folder", "folder": "/no" }),
        ] {
            assert!(understand(wrong.clone()).is_err(), "{wrong}");
        }
    }

    #[test]
    fn only_allowed_answers_about_links_are_understood() {
        let url = "https://example.com/";
        assert_eq!(
            understand_link_decision(&json!({ "where": "newTab", "url": url })),
            Ok(LinkDecision::Open {
                place: LinkPlace::NewTab,
                url: url.into(),
                new_hidden_tab_kind: None,
                new_tab_is_left_out_of_tab_lists: false,
            })
        );
        for place in ["newTab", "backgroundTab"] {
            let answer = json!({
                "where": place,
                "url": url,
                "newHiddenTabKind": "glance",
                "newTabIsLeftOutOfTabLists": true,
            });
            let Ok(LinkDecision::Open {
                new_hidden_tab_kind,
                new_tab_is_left_out_of_tab_lists,
                ..
            }) = understand_link_decision(&answer)
            else {
                panic!("{answer} should be understood");
            };
            assert_eq!(new_hidden_tab_kind.as_deref(), Some("glance"));
            assert!(new_tab_is_left_out_of_tab_lists);
        }
        assert_eq!(
            understand_link_decision(&json!({ "where": "nowhere" })),
            Ok(LinkDecision::Nowhere)
        );
        for wrong in [
            json!("newTab"),
            json!({ "where": "newTab" }),
            json!({ "url": url }),
            json!({ "where": "elsewhere", "url": url }),
            json!({ "where": "here", "url": "example.com" }),
            json!({ "where": "here", "url": "javascript:alert(1)" }),
            json!({ "where": "here", "url": url, "newHiddenTabKind": "glance" }),
            json!({ "where": "here", "url": url, "newTabIsLeftOutOfTabLists": true }),
            json!({ "where": "newTab", "url": url, "newHiddenTabKind": 1 }),
            json!({ "where": "newTab", "url": url, "newTabIsLeftOutOfTabLists": "yes" }),
        ] {
            assert!(understand_link_decision(&wrong).is_err(), "{wrong}");
        }
    }
}
