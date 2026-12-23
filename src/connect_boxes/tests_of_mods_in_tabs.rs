//! View mods that have a whole tab, at an address such as `mod://mine`. What you can try by
//! hand is in the tests of the checklist. Like the tests beside this, these go all the way
//! round, with only the web engine faked. See plans/19-mods-in-tabs-plan.md.

use super::tests::*;
use crate::{browser::PageEvent, temporary_folder::TemporaryFolder};
use gpui::{TestAppContext, VisualTestContext, point, px};
use serde_json::Value;

/// Says how often it was clicked since it started, and has an action that does the same.
const MINE: &str = r#"import { View, div } from "gpui-kit";
console.log("loaded");
export default class Mine extends View {
  actions = { count: () => this.count() };
  init() { this.clicks = 0; }
  count() { console.log(`clicked ${++this.clicks}`); }
  render() { return div().id("area").size_full().on_click(() => this.count()); }
}"#;

/// Each key does one thing to tabs. `shown` is the tab on screen.
const KEYS: &str = r#"import { closeTab, getOpenTabs, getShownTab, navigateTab, openTab, reloadTab, showTab } from "core/tabs";
import { findInPage } from "core/page";
const shown = () => getShownTab().id;
export default {
  actions: {
    open: () => { openTab("mod://mine"); },
    openBehind: () => { openTab("mod://mine", { show: false }); },
    openOther: ({ url }) => { openTab(url); },
    goToMod: () => navigateTab(shown(), "mod://mine"),
    goToPage: () => navigateTab(shown(), "https://example.com/there"),
    goToRefusedPage: () => navigateTab(shown(), "https://refused.example/"),
    showFirst: () => showTab(getOpenTabs()[0].id),
    showLast: () => showTab(getOpenTabs().at(-1).id),
    closeFirst: () => closeTab(getOpenTabs()[0].id),
    reload: () => reloadTab(shown()),
    find: async () => console.log("found " + (await findInPage({ tabId: shown(), text: "a" })).count),
    tell: () => console.log("tabs " + JSON.stringify({ shown: getShownTab(), all: getOpenTabs() })),
  },
};"#;

const SHORTCUTS: &str = r#"{
  "cmd-1": "keys.open", "cmd-2": "keys.openBehind", "cmd-3": "keys.goToMod",
  "cmd-4": "keys.goToPage", "cmd-5": "keys.showFirst", "cmd-6": "keys.showLast",
  "cmd-7": "keys.reload", "cmd-8": "keys.find", "cmd-9": "keys.tell", "cmd-0": "mine.count",
  "cmd-alt-1": "keys.closeFirst", "cmd-alt-2": "keys.goToRefusedPage",
  "cmd-alt-3": { "action": "keys.openOther", "arguments": { "url": "mod://later" } },
  "cmd-alt-4": { "action": "keys.openOther", "arguments": { "url": "mod://" } },
  "cmd-alt-5": { "action": "keys.openOther", "arguments": { "url": "mod://keys" } },
  "cmd-alt-6": { "action": "tab-opener.openTypedText", "arguments": { "text": "mod://mine" } },
  "cmd-l": "address-bar.focusAddressField", "cmd-f": null
}"#;

fn prepare() -> TemporaryFolder {
    let folder = TemporaryFolder::new();
    write_mod_of_kind(&folder, "data", "keys", KEYS);
    write_mod_in(&folder, "mine", MINE);
    folder.write("setup/configs/test/shortcuts.json", SHORTCUTS);
    folder
}

fn open_prepared(cx: &mut TestAppContext) -> (Setup, &mut VisualTestContext) {
    let (setup, cx) = open_in(prepare(), cx);
    setup.take_problems();
    (setup, cx)
}

/// What mods said since the last time, such as "clicked 1".
fn take_said(setup: &Setup) -> Vec<String> {
    let said = setup.take_problems().into_iter();
    said.map(|said| match said.split_once(" info: ") {
        Some((_, said)) => said.to_string(),
        None => said,
    })
    .collect()
}

fn press_and_hear(keys: &str, setup: &Setup, cx: &mut VisualTestContext) -> Vec<String> {
    setup.take_problems();
    press_keys(keys, cx);
    take_said(setup)
}

fn click_mod(setup: &Setup, cx: &mut VisualTestContext) -> Vec<String> {
    setup.take_problems();
    click(bounds_of("pages", cx).center(), cx);
    take_said(setup)
}

fn read_tabs(setup: &Setup, cx: &mut VisualTestContext) -> Value {
    let said = press_and_hear("cmd-9", setup, cx);
    serde_json::from_str(said[0].strip_prefix("tabs ").unwrap()).unwrap()
}

fn assert_no_problems(setup: &Setup, cx: &mut VisualTestContext) {
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 0, "{text}");
}

#[gpui::test]
fn a_mod_and_a_page_take_each_others_place(cx: &mut TestAppContext) {
    let (setup, cx) = open_prepared(cx);
    let tab = setup.web.open_tabs()[0];
    setup.web.set_title(tab, "A page", cx);
    assert_eq!(press_and_hear("cmd-3", &setup, cx), ["loaded"]);
    assert!(setup.web.open_tabs().is_empty());
    let tabs = read_tabs(&setup, cx);
    assert_eq!(tabs["all"].as_array().unwrap().len(), 1);
    assert_eq!(tabs["shown"]["id"], tab.to_string());
    assert_eq!(tabs["shown"]["title"], "mine");
    assert_eq!(tabs["shown"]["url"], "mod://mine");
    assert_eq!(click_mod(&setup, cx), ["clicked 1"]);

    // What its last page says too late isn't about the mod.
    setup.web.send(PageEvent::Closed(tab), cx);
    setup.web.send(PageEvent::Changed(tab), cx);
    assert_eq!(click_mod(&setup, cx), ["clicked 2"]);

    // Without a page to go to, the mod stays.
    press_keys("cmd-alt-2", cx);
    assert_eq!(click_mod(&setup, cx), ["clicked 3"]);

    press_keys("cmd-4", cx);
    assert_eq!(setup.web.open_tabs(), [tab]);
    assert_eq!(setup.web.calls(tab), ["load https://example.com/there"]);
    assert_eq!(read_tabs(&setup, cx)["shown"]["title"], "");
    assert_eq!(setup.find_shown_tab(cx), Some(tab));
    assert!(click_mod(&setup, cx).is_empty());
    // It starts again, with nothing from before.
    assert_eq!(press_and_hear("cmd-3", &setup, cx), ["loaded"]);
    assert_eq!(click_mod(&setup, cx), ["clicked 1"]);
}

#[gpui::test]
fn two_tabs_with_one_mod_have_their_own_state(cx: &mut TestAppContext) {
    let (setup, cx) = open_prepared(cx);
    assert_eq!(press_and_hear("cmd-1", &setup, cx), ["loaded"]);
    click_mod(&setup, cx);
    assert_eq!(click_mod(&setup, cx), ["clicked 2"]);
    // One that opens behind another tab starts when you see it.
    assert!(press_and_hear("cmd-2", &setup, cx).is_empty());
    assert_eq!(press_and_hear("cmd-6", &setup, cx), ["loaded"]);
    assert_eq!(click_mod(&setup, cx), ["clicked 1"]);
    // `tab-opener` shows the first that is open.
    assert!(press_and_hear("cmd-alt-6", &setup, cx).is_empty());
    assert_eq!(click_mod(&setup, cx), ["clicked 3"]);
    assert_eq!(read_tabs(&setup, cx)["all"].as_array().unwrap().len(), 3);

    // Closing this one stops only this one.
    press_keys("cmd-w", cx);
    assert_eq!(click_mod(&setup, cx), ["clicked 2"]);

    // Both get a new version, also one behind another tab.
    press_keys("cmd-1 cmd-5", cx);
    setup.write_mod("mine", &MINE.replace("clicked", "pressed"));
    setup.take_problems();
    wait_until_saves_are_noticed(cx);
    assert_eq!(take_said(&setup), ["loaded", "loaded"]);
    press_keys("cmd-6", cx);
    assert_eq!(click_mod(&setup, cx), ["pressed 1"]);
    assert_no_problems(&setup, cx);
}

#[gpui::test]
fn what_is_for_pages_does_nothing_in_a_mod(cx: &mut TestAppContext) {
    let (setup, cx) = open_prepared(cx);
    press_keys("cmd-1", cx);
    click_mod(&setup, cx);
    let keys = "cmd-7 cmd-r cmd-[ cmd-] cmd-= cmd--";
    assert!(press_and_hear(keys, &setup, cx).is_empty());
    assert_eq!(press_and_hear("cmd-8", &setup, cx), ["found 0"]);
    assert_eq!(click_mod(&setup, cx), ["clicked 2"]);
    let page = setup.web.open_tabs()[0];
    assert_eq!(setup.web.calls(page).len(), 1);
    assert_no_problems(&setup, cx);
}

#[gpui::test]
fn its_own_actions_work_while_its_tab_is_on_screen(cx: &mut TestAppContext) {
    let (setup, cx) = open_prepared(cx);
    assert_no_problems(&setup, cx);
    press_keys("cmd-1", cx);
    assert_eq!(press_and_hear("cmd-0", &setup, cx), ["clicked 1"]);
    press_keys("cmd-5", cx);
    let said = press_and_hear("cmd-0", &setup, cx);
    assert!(
        !said.iter().any(|said| said.contains("clicked")),
        "{said:?}"
    );
    assert_no_problems(&setup, cx);
    press_keys("cmd-6", cx);
    assert_eq!(press_and_hear("cmd-0", &setup, cx), ["clicked 2"]);

    // Only now is it known which actions the mod has.
    let wrong = SHORTCUTS.replace("mine.count", "mine.cuont");
    setup
        .folder
        .write("setup/configs/test/shortcuts.json", &wrong);
    wait_until_saves_are_noticed(cx);
    let (text, _) = setup.ask_for_problems(cx);
    assert!(text.contains("It has: count"), "{text}");
}

#[gpui::test]
fn a_tab_without_a_working_mod_says_why(cx: &mut TestAppContext) {
    let (setup, cx) = open_prepared(cx);
    for (key, why) in [
        ("cmd-alt-4", "not a mod's name"),
        ("cmd-alt-5", "it is a data mod"),
        ("cmd-alt-3", "not installed"),
    ] {
        press_keys(key, cx);
        let problem = bounds_of("mod-problems", cx);
        assert!(bounds_of("pages", cx).contains(&problem.center()));
        let (text, exit_code) = setup.ask_for_problems(cx);
        assert_eq!(exit_code, 1);
        assert!(text.contains(why), "{text}");
        if key != "cmd-alt-3" {
            // The problem goes away with the tab.
            press_keys("cmd-w", cx);
            assert_no_problems(&setup, cx);
        }
    }
    assert_eq!(read_tabs(&setup, cx)["shown"]["title"], "later");

    // The tab waits for it.
    setup.write_mod("later", MINE);
    let description = r#"{ "title": "Here now", "type": "view", "entry": "main.js", "core": "1" }"#;
    setup
        .folder
        .write("setup/configs/test/mods/later/mod.json", description);
    wait_until_saves_are_noticed(cx);
    assert_eq!(click_mod(&setup, cx), ["clicked 1"]);
    assert_eq!(read_tabs(&setup, cx)["shown"]["title"], "Here now");
    assert_no_problems(&setup, cx);
}

#[gpui::test]
fn a_mod_that_freezes_in_a_tab_is_started_again_once(cx: &mut TestAppContext) {
    let folder = prepare();
    let freezes = MINE.replace("count() {", "count() { while (true) {}");
    write_mod_in(&folder, "mine", &freezes);
    let (setup, cx) = open_in(folder, cx);
    press_keys("cmd-1", cx);
    click_mod(&setup, cx);
    let (text, _) = setup.ask_for_problems(cx);
    assert!(text.contains("It was started again."), "{text}");
    assert!(cx.debug_bounds("mod-problems").is_none());
    click_mod(&setup, cx);
    let (text, _) = setup.ask_for_problems(cx);
    assert!(text.contains("It stays stopped until"), "{text}");
    assert!(cx.debug_bounds("mod-problems").is_some());
    // The keyboard still works, and so does another tab with it.
    press_keys("cmd-w", cx);
    assert_no_problems(&setup, cx);
    assert!(press_and_hear("cmd-1", &setup, cx).contains(&"loaded".to_string()));
}

/// Until a mod has chosen the next tab, or you would see an empty window in between.
#[gpui::test]
fn a_closed_mod_stays_on_screen_until_the_next_tab(cx: &mut TestAppContext) {
    let folder = prepare();
    let slow = r#"import { getOpenTabs } from "core/tabs";
import { wait } from "core/data";
export default {
  decisions: {
    async "tab.onCloseDecision"() {
      await wait(100);
      return getOpenTabs()[0]?.id;
    },
  },
};"#;
    write_mod_of_kind(&folder, "data", "chooser", slow);
    let (setup, cx) = open_in(folder, cx);
    press_keys("cmd-1", cx);
    let page = setup.web.open_tabs()[0];
    let has_mod = |cx: &mut VisualTestContext| cx.debug_bounds("mod-contents").is_some();
    // So that nothing else on screen has one.
    setup
        .folder
        .write("setup/configs/test/layout.json", r#"{ "pages": true }"#);
    wait_until_saves_are_noticed(cx);
    assert!(has_mod(cx));
    click_mod(&setup, cx);
    press_keys("cmd-w", cx);
    assert!(has_mod(cx));
    // It can't be used any more.
    assert!(click_mod(&setup, cx).is_empty());
    wait_until_saves_are_noticed(cx);
    assert!(!has_mod(cx));
    assert_eq!(setup.find_shown_tab(cx), Some(page));

    // The same if every other tab closes meanwhile, so that there is no next one.
    press_keys("cmd-1 cmd-w cmd-alt-1", cx);
    wait_until_saves_are_noticed(cx);
    assert!(!has_mod(cx));
    assert!(setup.web.open_tabs().is_empty());
    assert_no_problems(&setup, cx);
}

#[gpui::test]
fn only_the_mod_on_screen_starts_after_a_restart(cx: &mut TestAppContext) {
    let mut first = cx.new_app();
    let (setup, window) = open_prepared(&mut first);
    press_keys("cmd-1 cmd-1", window);
    wait_until_saves_are_noticed(window);
    setup.take_problems();
    let (setup, cx) = open_again(setup, cx);
    let said = take_said(&setup);
    assert_eq!(said.iter().filter(|said| *said == "loaded").count(), 1);
    assert_eq!(click_mod(&setup, cx), ["clicked 1"]);
    let tabs = read_tabs(&setup, cx);
    let live: Vec<_> = tabs["all"].as_array().unwrap().iter().collect();
    let live: Vec<_> = live.iter().map(|tab| &tab["live"]).collect();
    assert_eq!(live, ["none", "ready", "ready"]);
    press_keys("cmd-w", cx);
    assert_eq!(click_mod(&setup, cx), ["clicked 1"]);
    assert_no_problems(&setup, cx);
}

/// The keyboard would otherwise stay in a page that you can't see.
#[gpui::test]
fn the_page_loses_the_keyboard_to_a_mod(cx: &mut TestAppContext) {
    let (setup, cx) = open_prepared(cx);
    let platform = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| window.focused(cx))
            .expect("nothing has the keyboard")
    };
    let of_page = platform(cx);
    for key in ["cmd-1", "cmd-5", "cmd-3"] {
        press_keys(key, cx);
        let has_page = key == "cmd-5";
        assert_eq!(platform(cx) == of_page, has_page, "{key}");
    }
    press_keys("cmd-4", cx);
    assert_eq!(setup.web.open_tabs().len(), 1);
    // Shortcuts work in each of them.
    assert!(!read_tabs(&setup, cx)["shown"].is_null());
}

#[gpui::test]
fn the_address_bar_replaces_a_mod_and_leads_to_one(cx: &mut TestAppContext) {
    let (setup, cx) = open_prepared(cx);
    let tab = setup.web.open_tabs()[0];
    let type_address = |address: &str, cx: &mut VisualTestContext| {
        press_keys("cmd-l", cx);
        cx.simulate_input(address);
        press_keys("enter", cx);
    };
    type_address("mod://mine", cx);
    assert!(setup.web.open_tabs().is_empty());
    assert_eq!(click_mod(&setup, cx), ["clicked 1"]);
    type_address("typed.example", cx);
    assert_eq!(setup.web.open_tabs(), [tab]);
    assert_eq!(setup.web.calls(tab), ["load https://typed.example"]);
    assert_eq!(setup.find_shown_tab(cx), Some(tab));
    assert_no_problems(&setup, cx);
}

/// Everything in a mod's tab is inside the area of the pages, beside the other panels.
#[gpui::test]
fn a_mod_fills_the_area_of_the_pages(cx: &mut TestAppContext) {
    let (setup, cx) = open_prepared(cx);
    let pages = bounds_of("pages", cx);
    press_keys("cmd-1", cx);
    assert_eq!(bounds_of("pages", cx), pages);
    setup.take_problems();
    for corner in [
        pages.origin + point(px(3.), px(3.)),
        pages.bottom_right() - point(px(3.), px(3.)),
    ] {
        click(corner, cx);
    }
    assert_eq!(take_said(&setup), ["clicked 1", "clicked 2"]);
}
