//! Whether the basics of `templates/horizontal-tabs/` work, in a config that is a copy of it.

use super::{tests::*, tests_of_test_config::VISITED_PAGE};
use crate::temporary_folder::TemporaryFolder;
use gpui::{TestAppContext, VisualTestContext};

pub(super) fn open_horizontal_tabs(cx: &mut TestAppContext) -> (Setup, &mut VisualTestContext) {
    let folder = TemporaryFolder::new();
    write_config_from_template(&folder, "horizontal-tabs");
    open_in(folder, cx)
}

#[gpui::test]
fn the_address_in_the_tab_suggests_tabs_and_visited_pages(cx: &mut TestAppContext) {
    const OPEN_PAGE: &str = "https://apple.example/open";
    const OPEN_ICON: &str = "letter of https://apple.example/open";
    const VISITED_ICON: &str = "letter of https://apple.example/visited";
    let (setup, cx) = open_horizontal_tabs(cx);
    // What you type opens in the blank tab that is there at the start.
    press_keys("cmd-l", cx);
    cx.simulate_input("example.com");
    press_keys("enter", cx);
    let tab = setup.web.open_tabs()[0];
    let last_call = |setup: &Setup| setup.web.calls(tab).last().unwrap().clone();
    assert_eq!(last_call(&setup), "load https://example.com");
    for url in [VISITED_PAGE, OPEN_PAGE] {
        setup.web.set_url(tab, url, cx);
        setup.web.reach(tab, url, cx);
    }
    assert!(cx.debug_bounds(VISITED_ICON).is_none());

    // The rows are below the bar, before anything is typed, and Escape hides them.
    press_keys("cmd-l", cx);
    let bar = bounds_of("panel horizontal-tabs", cx);
    assert!(bounds_of(VISITED_ICON, cx).top() > bar.bottom());
    press_keys("escape", cx);
    assert!(cx.debug_bounds(VISITED_ICON).is_none());

    // The first row is what was typed, the next one the open tab.
    press_keys("cmd-n", cx);
    cx.simulate_input("apple");
    press_keys("down enter", cx);
    assert_eq!(setup.find_shown_tab(cx), Some(tab));
    assert!(cx.debug_bounds(VISITED_ICON).is_none());

    // Below the open tab is its page, which opens in the tab on screen.
    press_keys("cmd-n", cx);
    cx.simulate_input("apple");
    press_keys("down down enter", cx);
    assert_eq!(setup.web.open_tabs().len(), 2);
    assert_eq!(address_of_newest_tab(&setup), format!("load {OPEN_PAGE}"));
    press_keys("cmd-w", cx);
    assert_eq!(setup.find_shown_tab(cx), Some(tab));

    // A visited page opens in the tab on screen too.
    press_keys("cmd-l", cx);
    cx.simulate_input("visited");
    cx.run_until_parked();
    click(bounds_of(VISITED_ICON, cx).center(), cx);
    assert_eq!(last_call(&setup), format!("load {VISITED_PAGE}"));
    assert_eq!(setup.web.open_tabs(), [tab]);

    // Enter without typing opens the address again, and not one of the suggestions.
    setup.web.set_url(tab, OPEN_PAGE, cx);
    press_keys("cmd-l", cx);
    cx.run_until_parked();
    press_keys("enter", cx);
    assert_eq!(last_call(&setup), format!("load {OPEN_PAGE}"));
    assert!(cx.debug_bounds(OPEN_ICON).is_some());
    let (problems, count) = setup.ask_for_problems(cx);
    assert_eq!(count, 0, "{problems}");
}

/// Its address is drawn from the items of `tab-organizer`, so those have the certificate too.
#[gpui::test]
fn the_address_in_the_tab_says_when_it_is_not_secure(cx: &mut TestAppContext) {
    let (setup, cx) = open_horizontal_tabs(cx);
    press_keys("cmd-l", cx);
    cx.simulate_input("dev.example");
    press_keys("enter", cx);
    assert_says_when_it_is_not_secure(&setup, cx);
}
