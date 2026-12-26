//! What data mods hear about, and what they decide. Like the tests beside this, these
//! go all the way round, with only the web engine faked.

use super::{tests::*, tests_of_floating_panels::choose_menu_item};
use crate::{
    browser::{LinkPress, PageEvent},
    tabs::TabId,
    temporary_folder::TemporaryFolder,
};
use gpui::{Modifiers, MouseButton, TestAppContext, VisualTestContext};
use std::time::Duration;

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
    press_keys("cmd-w", cx);
    let heard = take_heard(&setup);
    assert_eq!(names(&heard), ["tab.onClose", "tab.onShow"]);
    assert_eq!(heard[0].2["tab"]["title"], "News");
    assert_eq!(heard[0].2["closedBy"], "browser");
    assert_eq!(heard[0].2["wasShown"], true);
    assert_eq!(heard[1].2["previousTabId"], opened.to_string());
    press_keys("cmd-w", cx);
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
    press_keys("cmd-n cmd-n", cx);
    cx.run_until_parked();
    assert_eq!(take_heard(&setup).len(), 2);
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 1);
    let expected = "a-fails: it failed to handle tab.onOpen: oh no";
    assert!(text.contains(expected), "{text}");
    assert!(
        text.contains("setup/configs/test/mods/a-fails/main.js:3:"),
        "{text}"
    );
}

#[gpui::test]
fn events_during_a_reload_reach_the_new_version(cx: &mut TestAppContext) {
    let slow = r#"export default { events: { "tab.onClose": () => new Promise(() => {}) } };"#;
    let (setup, cx) = open_with_data_mods(&[("ears", slow)], cx);
    press_keys("cmd-n cmd-n cmd-w cmd-w cmd-w", cx);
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
        press_keys("cmd-n", window);
    }
    wait_until_saves_are_noticed(window);
    let (setup, cx) = open_again(setup, cx);
    assert!(take_heard(&setup).is_empty());
    press_keys("cmd-w", cx);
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
    let folder = TemporaryFolder::new();
    folder.write(
        "setup/settings.json",
        SETTINGS_OF_TESTS_THAT_NEVER_UNLOAD_TABS,
    );
    write_mod_of_kind(&folder, "data", "looper", code);
    let (setup, cx) = open_in(folder, cx);
    let before = setup.web.open_tabs().len();
    press_keys("cmd-n", cx);
    cx.run_until_parked();
    // The shortcut's action is the first step. Each step but the last opens one.
    assert_eq!(setup.web.open_tabs().len(), before + 15);
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 1);
    for expected in [
        "mods set each other off again and again: tab-opener (openNewTab), looper (tab.onOpen).",
        "setup/configs/test/mods/looper/main.js:3:",
    ] {
        assert!(text.contains(expected), "{expected}: {text}");
    }
    // Another beginning has its own limit, so the mod still works.
    press_keys("cmd-n", cx);
    cx.run_until_parked();
    assert_eq!(setup.web.open_tabs().len(), before + 30);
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
    press_keys("cmd-n", cx);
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
    let panel = bounds_of("panel vertical-tabs", cx);
    let (x, y) = (f32::from(panel.right()), f32::from(panel.bottom()));
    click(gpui::point(gpui::px(x - 20.), gpui::px(y - 20.)), cx);
}

#[gpui::test]
fn closed_tabs_can_be_reopened_also_after_a_restart(cx: &mut TestAppContext) {
    let mut first = cx.new_app();
    let (setup, window) = open_with_data_mods(&[], &mut first);
    click_reopen(window); // Nothing was closed yet.
    assert_eq!(setup.web.open_tabs().len(), 1);
    press_keys("cmd-n cmd-w", window);
    window.run_until_parked();
    click_reopen(window);
    let opened = "load https://example.com/";
    assert_eq!(setup.web.open_tabs().len(), 2);
    assert_eq!(address_of_newest_tab(&setup), opened);
    press_keys("cmd-w", window);
    wait_until_saves_are_noticed(window);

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
    press_keys("cmd-n cmd-w", cx);
    click_reopen(cx);
    assert_eq!(setup.web.open_tabs().len(), 1);
    // The shipped view asks for a query that this one doesn't have.
    let (text, _) = setup.ask_for_problems(cx);
    assert!(text.contains("has no query \"closedTabs\""), "{text}");
}

#[gpui::test]
fn the_start_page_is_one_line_in_a_mod(cx: &mut TestAppContext) {
    let shipped = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/test-config/configs/checklist/mods/tab-opener/main.js"
    ));
    let yours = shipped
        .unwrap()
        .replace("https://duckduckgo.com/", "https://mine.example/");
    let mut first = cx.new_app();
    let (setup, window) = open_with_data_mods(&[("tab-opener", &yours)], &mut first);
    assert_eq!(setup.web.open_tabs().len(), 1);
    assert_eq!(address_of_newest_tab(&setup), "load https://mine.example/");
    wait_until_saves_are_noticed(window);

    // Not when your tabs come back.
    let (setup, cx) = open_again(setup, cx);
    assert_eq!(setup.web.open_tabs().len(), 1);
    assert_eq!(address_of_newest_tab(&setup), "load https://example.com/");
    assert_eq!(setup.ask_for_problems(cx).1, 0);

    // Without the mod there is no start page, but the browser works.
    let mut third = cx.new_app();
    let (setup, cx) = open_with_data_mods(&[("tab-opener", "export default {};")], &mut third);
    assert!(setup.web.open_tabs().is_empty());
    press_keys("cmd-n", cx);
    assert!(setup.web.open_tabs().is_empty());
    let (text, _) = setup.ask_for_problems(cx);
    let expected = r#""cmd-n": the mod "tab-opener" has no action "openNewTab""#;
    assert!(text.contains(expected), "{text}");
}

#[gpui::test]
fn tabs_can_open_and_load_in_the_background(cx: &mut TestAppContext) {
    // The hiddenTabKind and isLeftOutOfTabLists are there as soon as the tab is: no frame draws
    // the tab without them.
    let code = test_mod(
        r#"const withoutKind = core.getOpenTabs().filter((tab) => tab.url.includes("behind") && !(tab.hiddenTabKind && tab.isLeftOutOfTabLists));
           this.sawItWithoutKind ||= withoutKind.length > 0;"#,
        r#"const [first] = core.getOpenTabs();
           if (this.kindRemoved) {
             const tab = core.getOpenTabs().at(-1);
             return report([tab.hiddenTabKind ?? "none", tab.isLeftOutOfTabLists]);
           }
           if (this.opened) {
             report([this.opened, core.getOpenTabs().at(-1), this.sawItWithoutKind]);
             core.setHiddenTabKind(this.opened, null);
             core.setTabIsLeftOutOfTabLists(this.opened, false);
             this.kindRemoved = true;
             return;
           }
           this.opened = core.openTab("https://behind.example/", { show: false, openerId: first.id, hiddenTabKind: "glance", isLeftOutOfTabLists: true });"#,
    );
    let mut first_app = cx.new_app();
    let (setup, window) = open_with(None, &[("vertical-tabs", &code)], &mut first_app);
    let first = setup.web.open_tabs()[0];
    click_panel(100., window);
    let opened = setup.web.open_tabs()[1];
    assert_eq!(setup.web.calls(opened), ["load https://behind.example/"]);
    assert_eq!(setup.find_shown_tab(window), Some(first));
    let report = setup.click_and_get_report(window);
    assert_eq!(report[0], opened.to_string());
    assert_eq!(report[1]["id"], opened.to_string());
    assert_eq!(report[1]["openerId"], first.to_string());
    assert_eq!(report[1]["hiddenTabKind"], "glance");
    assert_eq!(report[1]["isLeftOutOfTabLists"], true);
    assert_eq!(report[2], false);
    assert!(report[1].get("lastViewedAt").is_none());
    assert_eq!(
        setup.click_and_get_report(window),
        serde_json::json!(["none", false])
    );
    assert_eq!(setup.ask_for_problems(window).1, 0);
    wait_until_saves_are_noticed(window);

    // After a restart, only the page on screen is loaded.
    let code = test_mod("", "core.loadTab(core.getOpenTabs()[1].id);");
    write_mod_in(&setup.folder, "vertical-tabs", &code);
    let (setup, cx) = open_again(setup, cx);
    assert_eq!(setup.web.open_tabs(), [first]);
    for _ in 0..2 {
        click_panel(100., cx);
        assert_eq!(setup.web.open_tabs(), [first, opened]);
        assert_eq!(setup.web.calls(opened).len(), 1);
    }
    assert_eq!(setup.find_shown_tab(cx), Some(first));
}

#[gpui::test]
fn showing_a_tab_can_leave_the_keyboard_where_it_is(cx: &mut TestAppContext) {
    let code = r#"import { View } from "gpui-kit";
import { Input, InputState } from "gpui-base";
import * as core from "core/tabs";
export default class Field extends View {
  init() {
    this.field = InputState.new({});
    this.field.on("change", () => {
      const text = this.field.value();
      const [first, second] = core.getOpenTabs();
      if (text === "a") core.showTab(first.id, { focusPage: false });
      if (text === "ab") core.navigateTab(second.id, "data:,still-typing");
      if (text === "abc") core.showTab(second.id);
      if (text === "abcd") core.navigateTab(second.id, "data:,wrong");
    });
  }
  render() { return Input.new(this.field).size_full(); }
}"#;
    let (setup, cx) = open_with(None, &[("vertical-tabs", code)], cx);
    press_keys("cmd-n", cx);
    let tabs = setup.web.open_tabs();
    click_panel(100., cx);
    cx.simulate_input("ab");
    assert_eq!(setup.find_shown_tab(cx), Some(tabs[0]));
    let last_call = |tab| setup.web.calls(tab).last().unwrap().clone();
    assert_eq!(last_call(tabs[1]), "load data:,still-typing");
    cx.simulate_input("cd");
    assert_eq!(setup.find_shown_tab(cx), Some(tabs[1]));
    assert_ne!(last_call(tabs[1]), "load data:,wrong");
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

#[gpui::test]
fn options_that_make_no_sense_are_refused(cx: &mut TestAppContext) {
    for (request, expected) in [
        (
            "openTab(url, { shown: false })",
            "openTab() has no option \"shown\". It has: show, openerId, hiddenTabKind, isLeftOutOfTabLists",
        ),
        (
            "openTab(url, { show: 0 })",
            "`show` of openTab() is true or false, but got a number",
        ),
        (
            "openTab(url, { openerId: \"first\" })",
            "needs the `id` of a tab, but got \"first\"",
        ),
        (
            "openTab(url, { hiddenTabKind: 1 })",
            "openTab() takes a hiddenTabKind as text, or null for none, but got a number",
        ),
        (
            "openTab(url, { isLeftOutOfTabLists: \"yes\" })",
            "`isLeftOutOfTabLists` of openTab() is true or false, but got",
        ),
        (
            "setTabIsLeftOutOfTabLists(core.getOpenTabs()[0].id)",
            "setTabIsLeftOutOfTabLists() takes true or false after the tab's `id`, but got nothing",
        ),
        (
            "openTab(url, false)",
            "takes its options as one object, but got a boolean",
        ),
    ] {
        let mut cx = cx.new_app();
        let on_click = format!("const url = \"https://example.com/\"; core.{request};");
        let mods = [("vertical-tabs", &*test_mod("", &on_click))];
        let (setup, cx) = open_with(None, &mods, &mut cx);
        click_panel(100., cx);
        assert_eq!(setup.web.open_tabs().len(), 1);
        let (text, _) = setup.ask_for_problems(cx);
        assert!(text.contains(expected), "{expected}: {text}");
    }
}

/// The order that `tab-organizer` gives to tabs, as numbers in the order they opened.
fn read_order(setup: &Setup, cx: &mut VisualTestContext) -> String {
    let code = format!(
        "import {{ readFromDataMod }} from \"core/data\";\n{}",
        test_mod(
            r#"const ids = core.getOpenTabs().map((tab) => tab.id);
               const items = readFromDataMod("tab-organizer", "items").data ?? [];
               this.order = items.map((item) => ids.indexOf(item.id)).join(" ");"#,
            "report(this.order);",
        )
    );
    setup.write_mod("vertical-tabs", &code);
    wait_until_saves_are_noticed(cx);
    let report = setup.click_and_get_report(cx);
    report.as_str().unwrap().into()
}

#[gpui::test]
fn a_tab_opened_from_another_goes_below_it(cx: &mut TestAppContext) {
    let (setup, cx) = open_with_data_mods(&[], cx);
    press_keys("cmd-n cmd-n", cx);
    let tabs = setup.web.open_tabs();
    // Two from the first, then one from the first of those.
    let mut opened = Vec::new();
    for opener in [0, 0, 3] {
        let all: Vec<_> = tabs.iter().chain(&opened).copied().collect();
        let tab = TabId::new();
        let event = PageEvent::Opened {
            tab,
            opener: all[opener],
            url: "https://example.com/".into(),
            page: setup.web.page(tab),
        };
        setup.web.send(event, cx);
        opened.push(tab);
    }
    assert_eq!(read_order(&setup, cx), "0 3 5 4 1 2");
}

#[gpui::test]
fn data_mods_can_wait(cx: &mut TestAppContext) {
    let code = r#"import { wait } from "core/data";
export default { events: { async "tab.onShow"() {
  console.log("before");
  await wait(2000);
  console.log("after");
  await wait(20000).catch((error) => console.log(error.message));
} } };"#;
    let (setup, cx) = open_with_data_mods(&[("sleeper", code)], cx);
    // Halfway through its wait of 2 seconds, and then past it.
    let wait = |milliseconds, cx: &mut VisualTestContext| {
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(milliseconds));
        cx.run_until_parked();
    };
    wait(1000, cx);
    let said = setup.take_problems().join("\n");
    assert!(said.contains("before") && !said.contains("after"), "{said}");
    wait(1500, cx);
    let said = setup.take_problems().join("\n");
    assert!(said.contains("after"), "{said}");
    assert!(said.contains("from 0 to 9000, but got 20000"), "{said}");
}

/// A data mod that never finishes anything.
const STUCK: &str = r#"const never = () => new Promise(() => {});
export default {
  queries: { items: never, closedTabs: never },
  actions: { openNewTab: never, showNextTab: never, showPreviousTab: never, reopenLastClosedTab: never },
  events: { "browser.onStart": never, "tab.onOpen": never, "tab.onClose": never },
};"#;

#[gpui::test]
fn your_mods_can_be_ignored(cx: &mut TestAppContext) {
    let folder = TemporaryFolder::new();
    write_mod_of_kind(&folder, "data", "tab-organizer", STUCK);
    write_mod_of_kind(&folder, "data", "mine", STUCK);
    write_mod_in(&folder, "vertical-tabs", "broken(");
    let layout = folder.path().join("setup/configs/test/layout.json");
    std::fs::write(&layout, "broken").unwrap();
    folder.write(
        "setup/settings.json",
        r#"{ "config": "test", "siteMods": 1 }"#,
    );
    folder.write("setup/configs/test/shortcuts.json", "broken");
    folder.write("setup/configs/test/themes/default-light.json", "broken");
    std::fs::write(folder.path().join(IGNORE_YOUR_FILES), "").unwrap();
    let (setup, cx) = open_in(folder, cx);
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 0, "{text}");
    assert!(
        text.contains("\n\nSafe Mode: the browser runs a template from the app."),
        "{text}"
    );
    assert!(!text.contains("setup/"), "{text}");
    assert!(cx.debug_bounds("notice").is_some());
    choose_menu_item("Tabs", "New Tab", cx);
    press_keys("cmd-w", cx);
    choose_menu_item("Tabs", "Reopen Closed Tab", cx);
    assert!(cx.debug_bounds("panel horizontal-tabs").is_some());
    assert_eq!(setup.ask_for_problems(cx).1, 0);
    assert_eq!(std::fs::read_to_string(layout).unwrap(), "broken");
    // `check` still looks at your mods, so it needs their types.
    let types = setup
        .folder
        .path()
        .join("setup/reference/api/data-mods.d.ts");
    assert!(std::fs::read_to_string(types).unwrap().contains("mine"));
}

fn type_address(text: &str, cx: &mut VisualTestContext) {
    click(bounds_of("panel address-bar", cx).center(), cx);
    cx.simulate_input(text);
    press_keys("enter", cx);
    cx.run_until_parked();
}

#[gpui::test]
fn typed_text_is_an_address_or_a_search(cx: &mut TestAppContext) {
    let (setup, cx) = open_with_data_mods(&[], cx);
    let tab = setup.web.open_tabs()[0];
    for (typed, expected) in [
        ("example.com", "https://example.com"),
        (" example.com/a?b=c#d ", "https://example.com/a?b=c#d"),
        ("example.com:8080/a", "https://example.com:8080/a"),
        ("http://example.com/", "http://example.com/"),
        ("bücher.example", "https://bücher.example"),
        ("localhost:3000/a", "http://localhost:3000/a"),
        ("192.168.0.1", "http://192.168.0.1"),
        ("[::1]:80", "http://[::1]:80"),
        ("about:blank", "about:blank"),
        ("cats", "https://duckduckgo.com/?q=cats"),
        (
            "$& & c++",
            "https://duckduckgo.com/?q=%24%26%20%26%20c%2B%2B",
        ),
        (
            "what is example.com",
            "https://duckduckgo.com/?q=what%20is%20example.com",
        ),
        ("3.14", "https://duckduckgo.com/?q=3.14"),
        (
            "me@example.com",
            "https://duckduckgo.com/?q=me%40example.com",
        ),
        (
            "javascript:alert(1)",
            "https://duckduckgo.com/?q=javascript%3Aalert(1)",
        ),
    ] {
        type_address(typed, cx);
        let last = setup.web.calls(tab).last().unwrap().clone();
        assert_eq!(last, format!("load {expected}"), "{typed}");
    }
    let calls = setup.web.calls(tab).len();
    type_address("  ", cx);
    assert_eq!(setup.web.calls(tab).len(), calls);

    // Without a tab, it opens one.
    press_keys("cmd-w", cx);
    type_address("example.com", cx);
    assert_eq!(address_of_newest_tab(&setup), "load https://example.com");
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

#[gpui::test]
fn the_address_bar_gives_the_keyboard_back_to_the_page(cx: &mut TestAppContext) {
    let (setup, cx) = open_with_data_mods(&[], cx);
    let tab = setup.web.open_tabs()[0];
    let calls = setup.web.calls(tab).len();
    click(bounds_of("panel address-bar", cx).center(), cx);
    cx.simulate_input("never opened");
    press_keys("escape", cx);
    // This would go into the field, and open something.
    cx.simulate_input("x");
    press_keys("enter", cx);
    assert_eq!(setup.web.calls(tab).len(), calls);
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

#[gpui::test]
fn the_address_bar_has_buttons(cx: &mut TestAppContext) {
    let (setup, cx) = open_with_data_mods(&[], cx);
    let tab = setup.web.open_tabs()[0];
    setup.web.set_ways_to_go(tab, (true, true), cx);
    let bar = "panel address-bar";
    for x in [22., 54., 86.] {
        click_in(bar, x, 22., cx);
    }
    assert_eq!(setup.web.calls(tab)[1..], ["back", "forward", "reload"]);
    let right = f32::from(bounds_of(bar, cx).size.width);
    // The last one is for downloads.
    click_in(bar, right - 54., 22., cx);
    assert_eq!(setup.web.open_tabs().len(), 2);
    assert_eq!(
        address_of_newest_tab(&setup),
        "load https://duckduckgo.com/"
    );
    press_keys("cmd-w cmd-w", cx);
    // They do nothing now.
    for x in [22., 54., 86.] {
        click_in(bar, x, 22., cx);
    }
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

#[gpui::test]
fn the_shipped_tabs_have_a_menu(cx: &mut TestAppContext) {
    let (setup, cx) = open_with_data_mods(&[], cx);
    let tab = setup.web.open_tabs()[0];
    let first_row = middle_of_row(0);
    let choose = |number: usize, cx: &mut VisualTestContext| {
        choose_in_menu(number, 60., first_row + 18., cx);
    };
    choose(0, cx);
    assert_eq!(setup.web.calls(tab)[1..], ["reload"]);
    choose(1, cx);
    assert_eq!(setup.web.open_tabs().len(), 2);
    // Escape and a click outside close it.
    for outside in [None, Some(500.)] {
        right_click(gpui::point(gpui::px(60.), gpui::px(first_row)), cx);
        match outside {
            None => press_keys("escape", cx),
            Some(y) => click_panel(y, cx),
        }
        // Where "Close" was.
        click_panel(first_row + 41. + 36. * 3., cx);
        assert_eq!(setup.web.open_tabs().len(), 2);
    }
    choose(4, cx);
    assert_eq!(setup.web.open_tabs(), [tab]);
    choose(3, cx);
    assert!(setup.web.open_tabs().is_empty());
    assert_eq!(setup.ask_for_problems(cx).1, 0);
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
        cx.simulate_keystrokes(&vec!["cmd-n"; count].join(" "));
        cx.run_until_parked();
        let heard = take_heard(&setup);
        assert_eq!(heard.len(), count);
        let last = &heard[count - 1].2;
        println!("{count} tabs closed at once: {} to {last} ms", heard[0].2);
    }
}

const LINK: &str = "https://example.com/link";

fn press_of(url: &str) -> LinkPress {
    LinkPress {
        url: url.into(),
        modifiers: Modifiers::default(),
        mouse_button: Some(MouseButton::Left),
        wants_new_tab: false,
    }
}

fn press_with(modifiers: Modifiers) -> LinkPress {
    LinkPress {
        modifiers,
        ..press_of(LINK)
    }
}

/// What the page was asked to do since it loaded.
fn calls_since_load(setup: &Setup, tab: TabId) -> Vec<String> {
    setup.web.calls(tab).split_off(1)
}

/// A data mod that answers one decision with this code.
fn decider(decision: &str, answer: &str) -> String {
    format!(
        r#"import {{ wait }} from "core/data";
        import {{ getOpenTabs, openTab }} from "core/tabs";
        export default {{ decisions: {{ "{decision}": async (question) => {{ {answer} }} }} }};"#
    )
}

#[gpui::test]
fn the_shipped_rules_decide_where_links_open(cx: &mut TestAppContext) {
    let (setup, cx) = open_with_data_mods(&[], cx);
    let first = setup.web.open_tabs()[0];
    setup.web.press_link(first, press_of(LINK), cx);
    assert_eq!(calls_since_load(&setup, first), [format!("follow {LINK}")]);

    setup
        .web
        .press_link(first, press_with(Modifiers::command()), cx);
    let middle = LinkPress {
        mouse_button: Some(MouseButton::Middle),
        ..press_of(LINK)
    };
    setup.web.press_link(first, middle, cx);
    assert_eq!(setup.web.open_tabs().len(), 3);
    assert_eq!(setup.find_shown_tab(cx), Some(first));

    setup
        .web
        .press_link(first, press_with(Modifiers::command_shift()), cx);
    let tabs = setup.web.open_tabs();
    assert_eq!(tabs.len(), 4);
    assert_eq!(setup.find_shown_tab(cx), Some(tabs[3]));
    let mut refused = calls_since_load(&setup, first);
    refused.retain(|call| call.starts_with("refuse"));
    assert_eq!(refused, vec![format!("refuse {LINK}"); 3]);
    assert!(setup.take_problems().is_empty());
}

#[gpui::test]
fn without_mods_links_do_what_the_website_meant(cx: &mut TestAppContext) {
    let (setup, cx) = open_with_data_mods(&[("tab-organizer", "export default {};")], cx);
    let first = setup.web.open_tabs()[0];
    setup
        .web
        .press_link(first, press_with(Modifiers::command()), cx);
    let blank = LinkPress {
        wants_new_tab: true,
        ..press_of(LINK)
    };
    setup.web.press_link(first, blank, cx);
    let followed = vec![format!("follow {LINK}"); 2];
    assert_eq!(calls_since_load(&setup, first), followed);
    assert_eq!(setup.web.open_tabs().len(), 1);
}

#[gpui::test]
fn your_decision_comes_before_a_shipped_one(cx: &mut TestAppContext) {
    // By name alone, the shipped `tab-organizer` would be first.
    let yours = decider(
        "link.onPressDecision",
        r#"return { where: "here", url: "https://example.com/other" };"#,
    );
    let ears = listener(&["link.onPress"]);
    let (setup, cx) = open_with_data_mods(&[("zebra", &yours), ("ears", &ears)], cx);
    let first = setup.web.open_tabs()[0];
    setup.take_problems();
    setup
        .web
        .press_link(first, press_with(Modifiers::command()), cx);
    let calls = calls_since_load(&setup, first);
    assert_eq!(
        calls,
        [
            format!("refuse {LINK}"),
            "load https://example.com/other".into()
        ]
    );
    let heard = take_heard(&setup);
    assert_eq!(heard[0].2["where"], "here");
    assert_eq!(heard[0].2["url"], "https://example.com/other");
    assert_eq!(heard[0].2["modifiers"], serde_json::json!(["cmd"]));
}

#[gpui::test]
fn a_link_can_open_nowhere(cx: &mut TestAppContext) {
    let yours = decider("link.onPressDecision", r#"return { where: "nowhere" };"#);
    let ears = listener(&["link.onPress"]);
    let (setup, cx) = open_with_data_mods(&[("focus", &yours), ("ears", &ears)], cx);
    let first = setup.web.open_tabs()[0];
    setup.take_problems();
    setup.web.press_link(first, press_of(LINK), cx);
    assert_eq!(calls_since_load(&setup, first), [format!("refuse {LINK}")]);
    let heard = take_heard(&setup);
    assert_eq!(heard[0].2["where"], "nowhere");
    assert_eq!(heard[0].2["url"], LINK);
}

#[gpui::test]
fn a_decision_can_give_the_new_tab_a_kind_and_leave_it_out_of_tab_lists(cx: &mut TestAppContext) {
    let yours = decider(
        "link.onPressDecision",
        r#"return { where: "backgroundTab", url: question.url, newHiddenTabKind: "glance", newTabIsLeftOutOfTabLists: true };"#,
    );
    // What the tab is in the event, and in `getOpenTabs()` then.
    let ears = r#"import { getOpenTabs } from "core/tabs";
        export default { events: {
          "link.onPress": (event) => console.log("link.onPress", JSON.stringify(event)),
          "tab.onOpen": (event) => console.log("tab.onOpen", JSON.stringify([event.tab, getOpenTabs().find((tab) => tab.id === event.tab.id)])),
        } };"#;
    let (setup, cx) = open_with_data_mods(&[("glance", &yours), ("ears", ears)], cx);
    let first = setup.web.open_tabs()[0];
    setup.take_problems();
    setup.web.press_link(first, press_of(LINK), cx);
    let tabs = setup.web.open_tabs();
    assert_eq!(tabs.len(), 2);
    assert_eq!(setup.find_shown_tab(cx), Some(first));
    assert_eq!(calls_since_load(&setup, first)[0], format!("refuse {LINK}"));
    assert_eq!(setup.web.calls(tabs[1])[0], format!("load {LINK}"));
    let heard = take_heard(&setup);
    let pressed = heard.iter().find(|(_, event, _)| event == "link.onPress");
    let pressed = &pressed.expect("link.onPress should be heard").2;
    assert_eq!(pressed["where"], "backgroundTab");
    assert_eq!(pressed["newHiddenTabKind"], "glance");
    assert_eq!(pressed["newTabIsLeftOutOfTabLists"], true);
    let opened = heard.iter().find(|(_, event, _)| event == "tab.onOpen");
    let opened = &opened.expect("tab.onOpen should be heard").2;
    for tab in [&opened[0], &opened[1]] {
        assert_eq!(tab["id"], tabs[1].to_string());
        assert_eq!(tab["openerId"], first.to_string());
        assert_eq!(tab["hiddenTabKind"], "glance");
        assert_eq!(tab["isLeftOutOfTabLists"], true);
    }
}

#[gpui::test]
fn a_useless_decision_is_a_problem_and_counts_as_none(cx: &mut TestAppContext) {
    let cases = [
        (r#"throw new Error("oops");"#, "oops"),
        (
            r#"return { where: "somewhere", url: question.url };"#,
            "`where` must be one of those",
        ),
        (
            r#"return { where: "here" };"#,
            "`url` must be a full address",
        ),
        (
            r#"return { where: "here", url: "javascript:alert(1)" };"#,
            "`url` must be a full address",
        ),
        (
            r#"openTab("https://example.com");"#,
            "can't be used in a decision",
        ),
        (
            r#"return { where: "here", url: question.url, newHiddenTabKind: "glance" };"#,
            "they don't go with `where: \"here\"`",
        ),
        (
            r#"return { where: "newTab", url: question.url, newTabIsLeftOutOfTabLists: 1 };"#,
            "`newTabIsLeftOutOfTabLists` must be true or false",
        ),
    ];
    for (code, expected) in cases {
        let yours = decider("link.onPressDecision", code);
        let mut cx = cx.new_app();
        let (setup, cx) = open_with_data_mods(&[("wrong", &yours)], &mut cx);
        let first = setup.web.open_tabs()[0];
        setup.take_problems();
        setup.web.press_link(first, press_of(LINK), cx);
        assert_eq!(
            calls_since_load(&setup, first),
            [format!("follow {LINK}")],
            "{code}"
        );
        let problems = setup.take_problems().join("\n");
        assert!(problems.contains(expected), "{code}: {problems}");
        assert!(
            problems.contains("link.onPressDecision"),
            "{code}: {problems}"
        );
    }
}

#[gpui::test]
fn a_slow_decision_does_not_hold_a_link_for_long(cx: &mut TestAppContext) {
    let slow = decider(
        "link.onPressDecision",
        r#"await wait(1000); return { where: "nowhere" };"#,
    );
    let (setup, cx) = open_with_data_mods(&[("slow", &slow)], cx);
    let first = setup.web.open_tabs()[0];
    setup.take_problems();
    setup
        .web
        .press_link(first, press_with(Modifiers::command()), cx);
    assert!(calls_since_load(&setup, first).is_empty());
    cx.executor().advance_clock(Duration::from_millis(160));
    cx.run_until_parked();
    // The next one with an opinion is the shipped one, which did answer.
    assert_eq!(setup.web.open_tabs().len(), 2);
    let problems = setup.take_problems().join("\n");
    assert!(
        problems.contains("took longer than 150 milliseconds"),
        "{problems}"
    );

    cx.executor().advance_clock(Duration::from_secs(2));
    cx.run_until_parked();
    assert_eq!(setup.web.open_tabs().len(), 2);
    assert_eq!(calls_since_load(&setup, first), [format!("refuse {LINK}")]);
}

#[gpui::test]
fn a_decision_passes_an_event_that_still_runs(cx: &mut TestAppContext) {
    let busy = r#"import { wait } from "core/data";
        export default {
          events: { "link.onPress": () => wait(5000) },
          decisions: { "link.onPressDecision": ({ url }) => ({ where: "newTab", url }) },
        };"#;
    let (setup, cx) = open_with_data_mods(&[("busy", busy)], cx);
    let first = setup.web.open_tabs()[0];
    setup.web.press_link(first, press_of(LINK), cx);
    setup.web.press_link(first, press_of(LINK), cx);
    assert_eq!(setup.web.open_tabs().len(), 3);
}

/// Opens three tabs, so that the first is neither the newest nor viewed last.
fn open_three_tabs(setup: &Setup, cx: &mut VisualTestContext) -> Vec<TabId> {
    press_keys("cmd-n", cx);
    press_keys("cmd-n", cx);
    cx.run_until_parked();
    setup.web.open_tabs()
}

#[gpui::test]
fn the_most_recently_viewed_tab_is_next(cx: &mut TestAppContext) {
    for organizer in [None, Some(("tab-organizer", "export default {};"))] {
        let mut cx = cx.new_app();
        let (setup, cx) = open_with_data_mods(organizer.as_slice(), &mut cx);
        let tabs = open_three_tabs(&setup, cx);
        press_keys("cmd-w", cx);
        cx.run_until_parked();
        assert_eq!(setup.find_shown_tab(cx), Some(tabs[1]), "{organizer:?}");
    }
}

#[gpui::test]
fn a_mod_can_choose_the_next_tab(cx: &mut TestAppContext) {
    let first = decider("tab.onCloseDecision", "return getOpenTabs()[0].id;");
    let (setup, cx) = open_with_data_mods(&[("first", &first)], cx);
    let tabs = open_three_tabs(&setup, cx);
    press_keys("cmd-w", cx);
    cx.run_until_parked();
    assert_eq!(setup.find_shown_tab(cx), Some(tabs[0]));
    assert!(!setup.web.is_open(tabs[2]));
}

#[gpui::test]
fn a_tab_that_closes_cannot_be_next(cx: &mut TestAppContext) {
    let same = decider("tab.onCloseDecision", "return question.closingTab.id;");
    let (setup, cx) = open_with_data_mods(&[("same", &same)], cx);
    let tabs = open_three_tabs(&setup, cx);
    setup.take_problems();
    press_keys("cmd-w", cx);
    cx.run_until_parked();
    assert_eq!(setup.find_shown_tab(cx), Some(tabs[1]));
    let problems = setup.take_problems().join("\n");
    assert!(
        problems.contains("the `id` of another open tab"),
        "{problems}"
    );
}

#[gpui::test]
fn a_closed_page_stays_until_the_next_tab_is_known(cx: &mut TestAppContext) {
    let slow = decider(
        "tab.onCloseDecision",
        "await wait(1000); return getOpenTabs()[0].id;",
    );
    let (setup, cx) = open_with_data_mods(&[("slow", &slow)], cx);
    let tabs = open_three_tabs(&setup, cx);
    press_keys("cmd-w", cx);
    cx.run_until_parked();
    assert!(setup.web.is_open(tabs[2]), "its page is still on screen");
    cx.executor().advance_clock(Duration::from_millis(160));
    cx.run_until_parked();
    assert!(!setup.web.is_open(tabs[2]));
    assert_eq!(setup.find_shown_tab(cx), Some(tabs[1]));

    // A second press that comes too soon still closes the next one.
    press_keys("cmd-n cmd-w cmd-w", cx);
    cx.executor().advance_clock(Duration::from_millis(160));
    cx.run_until_parked();
    assert!(!setup.web.is_open(tabs[1]));
    assert_eq!(setup.find_shown_tab(cx), Some(tabs[0]));

    // What you do meanwhile comes first.
    press_keys("cmd-n", cx);
    let closed = *setup.web.open_tabs().last().unwrap();
    press_keys("cmd-w", cx);
    press_keys("cmd-n", cx);
    cx.run_until_parked();
    let newest = *setup.web.open_tabs().last().unwrap();
    assert!(!setup.web.is_open(closed));
    cx.executor().advance_clock(Duration::from_secs(2));
    cx.run_until_parked();
    assert_eq!(setup.find_shown_tab(cx), Some(newest));
}

#[gpui::test]
fn data_mods_hear_about_pages(cx: &mut TestAppContext) {
    let events = ["page.onNavigate", "page.onLoad", "page.onLoadFail"];
    let (setup, cx) = open_with_data_mods(&[("ears", &listener(&events))], cx);
    let tab = setup.web.open_tabs()[0];
    setup.take_problems();
    setup.web.reach(tab, LINK, cx);
    setup.web.reach(tab, LINK, cx);
    let url = LINK.to_string();
    let took = Duration::from_millis(1500);
    setup.web.send(
        PageEvent::Loaded {
            tab,
            url: url.clone(),
            took,
        },
        cx,
    );
    let problem = "no connection".to_string();
    setup
        .web
        .send(PageEvent::LoadFailed { tab, url, problem }, cx);
    let heard = take_heard(&setup);
    assert_eq!(names(&heard), events);
    assert_eq!(
        heard[0].2,
        serde_json::json!({ "tabId": tab.to_string(), "url": LINK })
    );
    assert_eq!(heard[1].2["milliseconds"], 1500);
    assert_eq!(heard[2].2["problem"], "no connection");
}

#[gpui::test]
fn a_mod_that_sends_a_page_round_in_circles_is_stopped(cx: &mut TestAppContext) {
    let restless = r#"import { navigateTab } from "core/tabs";
        let count = 0;
        export default { events: {
          "page.onNavigate": ({ tabId }) => navigateTab(tabId, `https://example.com/${++count}`),
        } };"#;
    let (setup, cx) = open_with_data_mods(&[("restless", restless)], cx);
    let tab = setup.web.open_tabs()[0];
    setup.take_problems();
    setup.web.reach(tab, LINK, cx);
    for step in 1..40 {
        // As WebKit would, for each address that was asked for.
        let asked = setup.web.calls(tab).last().unwrap().clone();
        let url = asked.strip_prefix("load ").unwrap().to_string();
        setup.web.reach(tab, &url, cx);
        if setup.web.calls(tab).last() == Some(&asked) {
            assert!(step < 20);
            let problems = setup.take_problems().join("\n");
            assert!(problems.contains("set each other off"), "{problems}");
            return;
        }
    }
    panic!("nothing stopped it");
}

#[gpui::test]
fn history_remembers_visits_also_while_it_reloads(cx: &mut TestAppContext) {
    let folder = TemporaryFolder::new();
    let view = format!(
        "import {{ readFromDataMod }} from \"core/data\";\n{}",
        test_mod(
            r#"const visits = readFromDataMod("history", "visits", { search: "EXAMPLE" }).data ?? [];
               this.text = visits.map(({ title, url }) => `${title}=${url}`).join(" ");"#,
            "report(this.text);",
        )
    );
    write_mod_in(&folder, "vertical-tabs", &view);
    let (setup, cx) = open_in(folder, cx);
    let tab = setup.web.open_tabs()[0];
    setup.web.reach(tab, "https://example.com/1", cx);
    setup.web.set_title(tab, "One", cx);
    let url = "https://example.com/1".to_string();
    let took = Duration::ZERO;
    setup.web.send(PageEvent::Loaded { tab, url, took }, cx);
    setup.web.reach(tab, "about:blank", cx);

    let code = std::fs::read_to_string("mods/history/main.js").unwrap();
    write_mod_of_kind(&setup.folder, "data", "history", &code);
    setup.web.reach(tab, "https://example.com/2", cx);
    wait_until_saves_are_noticed(cx);
    setup.web.reach(tab, "https://example.com/3", cx);
    assert_eq!(
        setup.click_and_get_report(cx),
        "=https://example.com/3 =https://example.com/2 One=https://example.com/1"
    );
}

#[gpui::test]
fn history_puts_the_pages_visited_most_first(cx: &mut TestAppContext) {
    let folder = TemporaryFolder::new();
    let view = format!(
        "import {{ readFromDataMod }} from \"core/data\";\nimport {{ runAction }} from \"core/actions\";\n{}",
        test_mod(
            r#"const pages = readFromDataMod("history", "pages", { search: "EXAMPLE.com" }).data ?? [];
               this.text = pages.map(({ url, visits }) => `${url}×${visits}`).join(" ");"#,
            r#"report(this.text);
               if (!this.forgot) runAction("history.forget", { url: "https://example.com/often#part" });
               this.forgot = true;"#,
        )
    );
    write_mod_in(&folder, "vertical-tabs", &view);
    let (setup, cx) = open_in(folder, cx);
    let tab = setup.web.open_tabs()[0];
    for url in ["often", "new", "often#part"] {
        setup
            .web
            .reach(tab, &format!("https://example.com/{url}"), cx);
    }
    // What was saved before counts too.
    let code = std::fs::read_to_string("mods/history/main.js").unwrap();
    write_mod_of_kind(&setup.folder, "data", "history", &code);
    wait_until_saves_are_noticed(cx);
    setup.web.reach(tab, "https://example.com/often", cx);
    setup.web.reach(tab, "https://other.example/", cx);
    assert_eq!(
        setup.click_and_get_report(cx),
        "https://example.com/often×3 https://example.com/new×1"
    );
    assert_eq!(
        setup.click_and_get_report(cx),
        "https://example.com/often×2 https://example.com/new×1"
    );
}

/// Only measures: `cargo test --release how_long_links -- --ignored --nocapture`.
#[gpui::test]
#[ignore]
fn how_long_links_and_visits_take(cx: &mut TestAppContext) {
    // With a full history, and the button that reads closed tabs on screen.
    let full = std::fs::read_to_string("mods/history/main.js").unwrap();
    let full = full.replace(
        r#""browser.onStart": forgetOldVisits,"#,
        r#"async "browser.onStart"() {
          await saveItem(Array.from({ length: MOST_VISITS }, (_, index) => (
            { type: "visit", url: `https://example.com/${index}`, title: "A title of a page", visitedAt: index })));
        },"#,
    );
    for mods in [vec![], vec![("history", full.as_str())]] {
        let mut cx = cx.new_app();
        let (setup, cx) = open_with_data_mods(&mods, &mut cx);
        let first = setup.web.open_tabs()[0];
        let mut times = Vec::new();
        for _ in 0..20 {
            let began = std::time::Instant::now();
            setup.web.press_link(first, press_of(LINK), cx);
            times.push(began.elapsed());
        }
        assert_eq!(calls_since_load(&setup, first).len(), 20);
        times.sort();
        println!(
            "visits saved: {}, a link: {:?}, slowest {:?}",
            !mods.is_empty(),
            times[10],
            times[19]
        );
        let mut times = Vec::new();
        for index in 0..20 {
            let began = std::time::Instant::now();
            setup
                .web
                .reach(first, &format!("https://example.com/new/{index}"), cx);
            times.push(began.elapsed());
        }
        times.sort();
        println!("   a visit: {:?}, slowest {:?}", times[10], times[19]);
    }
}

// Step 8 of plans/12-hooks-plan.md: things that people ask for.

#[gpui::test]
fn a_mod_can_keep_at_most_20_tabs(cx: &mut TestAppContext) {
    let code = r#"import { closeTab, getOpenTabs, openTab } from "core/tabs";
/** @satisfies {import("core/data").DataMod} */
const dataMod = {
  events: {
    "browser.onStart"() { for (let i = 0; i < 30; i++) openTab("https://many.example/"); },
    "tab.onOpen"({ tab }) {
      const tooMany = getOpenTabs().length - 20;
      const others = getOpenTabs().filter(({ id }) => id !== tab.id);
      others.sort((a, b) => (a.lastViewedAt ?? a.openedAt) - (b.lastViewedAt ?? b.openedAt));
      for (const { id } of others.slice(0, Math.max(0, tooMany))) closeTab(id);
    },
  },
};
export default dataMod;"#;
    let folder = TemporaryFolder::new();
    folder.write(
        "setup/settings.json",
        SETTINGS_OF_TESTS_THAT_NEVER_UNLOAD_TABS,
    );
    write_mod_of_kind(&folder, "data", "at-most-20", code);
    let (setup, cx) = open_in(folder, cx);
    wait_until_saves_are_noticed(cx);
    assert_eq!(setup.web.open_tabs().len(), 20);
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 0, "{text}");
}

#[gpui::test]
fn a_mod_can_open_links_to_other_websites_in_the_background(cx: &mut TestAppContext) {
    let code = r#"import { getOpenTabs } from "core/tabs";
const findHost = (url) => /^https?:\/\/([^/?#]+)/.exec(url)?.[1];
export default {
  decisions: {
    "link.onPressDecision"({ tabId, url }) {
      const from = getOpenTabs().find(({ id }) => id === tabId);
      if (from && findHost(from.url) !== findHost(url)) return { where: "backgroundTab", url };
    },
  },
};"#;
    let folder = TemporaryFolder::new();
    write_mod_of_kind(&folder, "data", "other-websites", code);
    let (setup, cx) = open_in(folder, cx);
    let tab = setup.web.open_tabs()[0];
    for (url, expected) in [("https://example.com/b", 1), ("https://other.example/", 2)] {
        let press = crate::browser::LinkPress {
            url: url.into(),
            modifiers: gpui::Modifiers::default(),
            mouse_button: Some(gpui::MouseButton::Left),
            wants_new_tab: false,
        };
        setup.web.press_link(tab, press, cx);
        assert_eq!(setup.web.open_tabs().len(), expected, "{url}");
    }
    assert_eq!(setup.find_shown_tab(cx), Some(tab));
}

#[gpui::test]
fn a_mod_can_show_how_long_pages_took(cx: &mut TestAppContext) {
    let times = r#"import { getAllItems, saveItem } from "core/data";
export default {
  queries: { list: () => getAllItems() },
  events: { "page.onLoad": async ({ url, milliseconds }) => { await saveItem({ url, milliseconds }); } },
};"#;
    let folder = TemporaryFolder::new();
    write_mod_of_kind(&folder, "data", "load-times", times);
    let view = format!(
        "import {{ readFromDataMod }} from \"core/data\";\n{}",
        test_mod(
            r#"this.times = readFromDataMod("load-times", "list").data;"#,
            "report(this.times.map(({ milliseconds }) => milliseconds));",
        )
    );
    write_mod_in(&folder, "vertical-tabs", &view);
    let (setup, cx) = open_in(folder, cx);
    let loaded = crate::browser::PageEvent::Loaded {
        tab: setup.web.open_tabs()[0],
        url: "https://example.com/".into(),
        took: std::time::Duration::from_millis(250),
    };
    setup.web.send(loaded, cx);
    assert_eq!(setup.click_and_get_report(cx), serde_json::json!([250]));
}
