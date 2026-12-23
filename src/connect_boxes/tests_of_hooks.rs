//! What data mods hear about, and what they decide. Like the tests beside this, these
//! go all the way round, with only the web engine faked.

use super::tests::*;
use crate::{browser::PageEvent, tabs::TabId, temporary_folder::TemporaryFolder};
use gpui::{TestAppContext, VisualTestContext};
use std::time::Instant;

/// A data mod that says what it hears of these events, with `console.log`.
fn listener(events: &[&str]) -> String {
    let events = events.iter().map(|event| {
        format!(r#""{event}": (event) => console.log("{event}", JSON.stringify(event))"#)
    });
    let events: Vec<_> = events.collect();
    format!("export default {{ events: {{ {} }} }};", events.join(", "))
}

const TAB_EVENTS: [&str; 3] = ["tab.onOpen", "tab.onShow", "tab.onClose"];

fn open_with_data_mods<'a>(
    data_mods: &[(&str, &str)],
    cx: &'a mut TestAppContext,
) -> (Setup, &'a mut VisualTestContext) {
    let folder = TemporaryFolder::new();
    for (name, code) in data_mods {
        write_mod_of_kind(&folder, "data", name, code);
    }
    open_in(folder, cx)
}

/// What [`listener`]s heard since the last time: the mod, the event and its arguments.
fn take_heard(setup: &Setup) -> Vec<(String, String, serde_json::Value)> {
    let said = setup.take_problems().into_iter();
    said.filter_map(|said| {
        let (name, said) = said.split_once(" info: ")?;
        let (event, arguments) = said.split_once(' ')?;
        let arguments = serde_json::from_str(arguments).ok()?;
        Some((name.to_string(), event.to_string(), arguments))
    })
    .collect()
}

fn names(heard: &[(String, String, serde_json::Value)]) -> Vec<&str> {
    heard.iter().map(|(_, event, _)| event.as_str()).collect()
}

#[gpui::test]
fn data_mods_hear_about_tabs(cx: &mut TestAppContext) {
    let (setup, cx) = open_with_data_mods(&[("ears", &listener(&TAB_EVENTS))], cx);
    let first = setup.web.open_tabs()[0];
    setup.take_problems();

    let opened = TabId::new();
    let event = PageEvent::Opened {
        tab: opened,
        opener: first,
        url: "https://example.com/".into(),
        page: setup.web.page(opened),
    };
    setup.web.send(event, cx);
    let heard = take_heard(&setup);
    assert_eq!(names(&heard), ["tab.onOpen", "tab.onShow"]);
    let tab = &heard[0].2["tab"];
    assert_eq!(heard[0].2["openedBy"], "page");
    assert_eq!(tab["id"], opened.to_string());
    assert_eq!(tab["openerId"], first.to_string());
    let shown = serde_json::json!({
        "tabId": opened.to_string(), "previousTabId": first.to_string(),
    });
    assert_eq!(heard[1].2, shown);

    setup.web.set_title(opened, "News", cx);
    assert!(take_heard(&setup).is_empty());
    cx.simulate_keystrokes("cmd-w");
    let heard = take_heard(&setup);
    assert_eq!(names(&heard), ["tab.onClose", "tab.onShow"]);
    assert_eq!(heard[0].2["tab"]["title"], "News");
    assert_eq!(heard[0].2["closedBy"], "browser");
    assert_eq!(heard[0].2["wasShown"], true);
    assert_eq!(heard[1].2["previousTabId"], opened.to_string());
    cx.simulate_keystrokes("cmd-w");
    assert_eq!(names(&take_heard(&setup)), ["tab.onClose"]);
}

#[gpui::test]
fn one_that_fails_does_not_stop_another(cx: &mut TestAppContext) {
    let fails = r#"export default { events: { async "tab.onOpen"() {
  await null;
  throw new Error("oh no");
} } };"#;
    let mods = [("a-fails", fails), ("ears", &listener(&["tab.onOpen"]))];
    let (setup, cx) = open_with_data_mods(&mods, cx);
    setup.take_problems();
    cx.simulate_keystrokes("cmd-t cmd-t");
    cx.run_until_parked();
    assert_eq!(take_heard(&setup).len(), 2);
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 1);
    let expected = "a-fails: it failed to handle tab.onOpen: oh no";
    assert!(text.contains(expected), "{text}");
    assert!(text.contains("setup/mods/a-fails/main.js:3:"), "{text}");
}

#[gpui::test]
fn events_during_a_reload_reach_the_new_version(cx: &mut TestAppContext) {
    let slow = r#"export default { events: { "tab.onClose": () => new Promise(() => {}) } };"#;
    let (setup, cx) = open_with_data_mods(&[("ears", slow)], cx);
    cx.simulate_keystrokes("cmd-t cmd-t cmd-w cmd-w cmd-w");
    setup.take_problems();
    write_mod_of_kind(&setup.folder, "data", "ears", &listener(&["tab.onClose"]));
    assert_eq!(setup.ask_for_problems(cx).1, 0);
    // The old version had begun with the first.
    assert_eq!(names(&take_heard(&setup)), ["tab.onClose", "tab.onClose"]);
}

#[gpui::test]
fn tabs_that_come_back_are_no_news(cx: &mut TestAppContext) {
    let mut first = cx.new_app();
    let (setup, window) = open_with_data_mods(&[("ears", &listener(&TAB_EVENTS))], &mut first);
    for _ in 0..9 {
        window.simulate_keystrokes("cmd-t");
    }
    wait_a_second(window);
    let (setup, cx) = open_again(setup, cx);
    assert!(take_heard(&setup).is_empty());
    cx.simulate_keystrokes("cmd-w");
    assert_eq!(
        names(&take_heard(&setup)),
        ["tab.onClose", "tab.onShow"],
        "it should hear about what happens after that"
    );
}

#[gpui::test]
fn mods_that_set_each_other_off_are_stopped(cx: &mut TestAppContext) {
    let code = r#"import { openTab } from "core/tabs";
export default { events: { "tab.onOpen"() {
  openTab("https://again.example/");
} } };"#;
    let (setup, cx) = open_with_data_mods(&[("looper", code)], cx);
    let before = setup.web.open_tabs().len();
    cx.simulate_keystrokes("cmd-t");
    cx.run_until_parked();
    // The one you opened, and one for each step but the last.
    assert_eq!(setup.web.open_tabs().len(), before + 16);
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 1);
    for expected in [
        "mods set each other off again and again: looper (tab.onOpen).",
        "setup/mods/looper/main.js:3:",
    ] {
        assert!(text.contains(expected), "{expected}: {text}");
    }
    // Another beginning has its own limit, so the mod still works.
    cx.simulate_keystrokes("cmd-t");
    cx.run_until_parked();
    assert_eq!(setup.web.open_tabs().len(), before + 32);
}

#[gpui::test]
fn tabs_change_only_while_an_action_or_event_runs(cx: &mut TestAppContext) {
    let code = r#"import { openTab } from "core/tabs";
export default { events: { "tab.onShow"() {
  later().catch((error) => console.log(error.message));
} } };
async function later() {
  for (let i = 0; i < 20; i++) await null;
  openTab("https://late.example/");
}"#;
    let (setup, cx) = open_with_data_mods(&[("late", code)], cx);
    cx.simulate_keystrokes("cmd-t");
    cx.run_until_parked();
    let said = setup.take_problems().join("\n");
    assert!(
        said.contains("works only until an action or event has finished"),
        "{said}"
    );
    assert_eq!(setup.web.open_tabs().len(), 2);
}

/// Clicks the button at the bottom right of the shipped tabs.
fn click_reopen(cx: &mut VisualTestContext) {
    let panel = bounds_of("place vertical-tabs", cx);
    let (x, y) = (f32::from(panel.right()), f32::from(panel.bottom()));
    click(gpui::point(gpui::px(x - 20.), gpui::px(y - 20.)), cx);
}

#[gpui::test]
fn closed_tabs_can_be_reopened_also_after_a_restart(cx: &mut TestAppContext) {
    let mut first = cx.new_app();
    let (setup, window) = open_with_data_mods(&[], &mut first);
    click_reopen(window); // Nothing was closed yet.
    assert_eq!(setup.web.open_tabs().len(), 1);
    window.simulate_keystrokes("cmd-t cmd-w");
    window.run_until_parked();
    click_reopen(window);
    let opened = "load https://example.com/";
    assert_eq!(setup.web.open_tabs().len(), 2);
    assert_eq!(address_of_newest_tab(&setup), opened);
    window.simulate_keystrokes("cmd-w");
    wait_a_second(window);

    let (setup, cx) = open_again(setup, cx);
    assert_eq!(setup.web.open_tabs().len(), 1);
    click_reopen(cx);
    assert_eq!(setup.web.open_tabs().len(), 2);
    assert_eq!(address_of_newest_tab(&setup), opened);
    click_reopen(cx); // It is gone from the list.
    assert_eq!(setup.web.open_tabs().len(), 2);
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

#[gpui::test]
fn without_history_there_is_no_button_to_reopen(cx: &mut TestAppContext) {
    let (setup, cx) = open_with_data_mods(&[("history", "export default {};")], cx);
    cx.simulate_keystrokes("cmd-t cmd-w");
    click_reopen(cx);
    assert_eq!(setup.web.open_tabs().len(), 1);
    // The shipped view asks for a query that this one doesn't have.
    let (text, _) = setup.ask_for_problems(cx);
    assert!(text.contains("has no query \"closedTabs\""), "{text}");
}

/// Prints how long events take. Run it with
/// `cargo test --release how_long_events_take -- --ignored --nocapture`.
#[gpui::test]
#[ignore = "it only measures"]
fn how_long_events_take(cx: &mut TestAppContext) {
    for count in [1, 100] {
        let mut cx = cx.new_app();
        let code = format!(
            r#"import {{ closeTab, getOpenTabs }} from "core/tabs";
let started;
export default {{ events: {{
  "tab.onOpen"() {{
    const tabs = getOpenTabs();
    if (tabs.length <= {count}) return;
    started = Date.now();
    for (const tab of tabs.slice(0, {count})) closeTab(tab.id);
  }},
  "tab.onClose"() {{ console.log("heard", Date.now() - started); }},
}} }};"#
        );
        let (setup, cx) = open_with_data_mods(&[("ears", &code)], &mut cx);
        cx.simulate_keystrokes(&vec!["cmd-t"; count].join(" "));
        cx.run_until_parked();
        let heard = take_heard(&setup);
        assert_eq!(heard.len(), count);
        let last = &heard[count - 1].2;
        println!("{count} tabs closed at once: {} to {last} ms", heard[0].2);
    }
}
