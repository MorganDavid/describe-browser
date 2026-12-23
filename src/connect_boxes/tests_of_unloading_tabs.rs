//! Unloading tabs, all the way round: from `settings.json` and macOS to what data mods hear
//! and see. Only the web engine is faked. The rules are tested in
//! src/deciding_which_tabs_to_unload.rs, and the browser in src/browser/unloading_tabs.rs.

use super::tests::*;
use crate::{deciding_which_tabs_to_unload::HowShortMemoryIs, temporary_folder::TemporaryFolder};
use gpui::{TestAppContext, VisualTestContext};

/// Says what it hears with `console.log`: each unloaded tab, with what `getOpenTabs()` says
/// about it then, and the `live` of every tab when the browser starts.
const LISTENER: &str = r#"import { getOpenTabs } from "core/tabs";
export default { events: {
  "tab.onUnload": (event) => {
    const tab = getOpenTabs().find((tab) => tab.id === event.tabId);
    console.log("tab.onUnload", JSON.stringify({ ...event, live: tab.live }));
  },
  "browser.onStart": () => console.log("browser.onStart", JSON.stringify(getOpenTabs().map((tab) => tab.live))),
} };"#;

fn open_with_settings<'a>(
    settings: &str,
    cx: &'a mut TestAppContext,
) -> (Setup, &'a mut VisualTestContext) {
    let folder = TemporaryFolder::new();
    folder.write("setup/settings.json", settings);
    write_mod_of_kind(&folder, "data", "ears", LISTENER);
    open_in(folder, cx)
}

/// What [`LISTENER`] heard since the last time: each event and its arguments.
fn take_heard(setup: &Setup) -> Vec<(String, serde_json::Value)> {
    let said = setup.take_problems().into_iter();
    said.filter_map(|said| {
        let (_, said) = said.split_once("ears info: ")?;
        let (event, arguments) = said.split_once(' ')?;
        Some((event.into(), serde_json::from_str(arguments).ok()?))
    })
    .collect()
}

fn unloaded(tab: crate::tabs::TabId, because: &str) -> (String, serde_json::Value) {
    let event =
        serde_json::json!({ "tabId": tab.to_string(), "because": because, "live": "unloaded" });
    ("tab.onUnload".into(), event)
}

#[gpui::test]
fn opening_one_tab_more_than_maximum_loaded_tabs_unloads_the_one_shown_longest_ago(
    cx: &mut TestAppContext,
) {
    let settings = r#"{ "config": "test", "tabs": { "maximumLoadedTabs": 2 } }"#;
    let (setup, cx) = open_with_settings(settings, cx);
    let first = setup.web.open_tabs()[0];
    press_keys("cmd-n", cx);
    let second = setup.web.open_tabs()[1];
    take_heard(&setup);
    assert_eq!(setup.web.open_tabs().len(), 2);

    press_keys("cmd-n", cx);
    assert_eq!(take_heard(&setup), [unloaded(first, "tooManyLoaded")]);
    assert_eq!(setup.web.open_tabs().len(), 2);
    assert!(!setup.web.is_open(first));

    // A lower maximum applies as soon as the file is saved.
    let settings = r#"{ "config": "test", "tabs": { "maximumLoadedTabs": 1 } }"#;
    setup.folder.write("setup/settings.json", settings);
    wait_until_saves_are_noticed(cx);
    assert_eq!(take_heard(&setup), [unloaded(second, "tooManyLoaded")]);
    assert_eq!(setup.web.open_tabs().len(), 1);

    // Showing one brings it back.
    press_keys("cmd-w", cx);
    let shown = setup.web.open_tabs();
    assert_eq!(shown.len(), 1);
    let calls = setup.web.calls(shown[0]);
    assert!(calls[0].starts_with("restore "), "{calls:?}");
}

#[gpui::test]
fn when_memory_is_very_short_every_tab_not_shown_is_unloaded_and_none_after_a_restart(
    cx: &mut TestAppContext,
) {
    let mut first_app = cx.new_app();
    let settings = r#"{ "config": "test" }"#;
    let (setup, window) = open_with_settings(settings, &mut first_app);
    let first = setup.web.open_tabs()[0];
    press_keys("cmd-n", window);
    take_heard(&setup);

    setup
        .memory_levels
        .unbounded_send(HowShortMemoryIs::VeryShort)
        .unwrap();
    window.run_until_parked();
    assert_eq!(take_heard(&setup), [unloaded(first, "memoryIsShort")]);

    // Where it was is only kept in memory.
    wait_until_saves_are_noticed(window);
    let (setup, _) = open_again(setup, cx);
    let heard = take_heard(&setup);
    let started = heard.iter().find(|(event, _)| event == "browser.onStart");
    let lives = &started.unwrap().1;
    assert_eq!(lives[0], "none");
}

#[gpui::test]
fn a_mistake_in_the_settings_for_tabs_is_reported(cx: &mut TestAppContext) {
    let settings = r#"{ "config": "test", "tabs": { "maximumLoadedTabs": 0 } }"#;
    let (setup, cx) = open_with_settings(settings, cx);
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 1);
    assert!(
        text.contains("\"maximumLoadedTabs\" must be at least 1"),
        "{text}"
    );
}
