//! Whether the basics of `templates/vertical-tabs/` work, in a config that is a copy of it: its layout, its shortcuts and its own
//! mods. How its panel slides in and what its menus do is tested beside the same things of other
//! configs, in tests_of_floating_panels.rs, tests_of_core_actions.rs and tests_of_test_config.rs.

use super::{tests::*, tests_of_floating_panels::*, tests_of_test_config::*};
use crate::{browser::WebsiteData, temporary_folder::TemporaryFolder};
use gpui::{TestAppContext, VisualTestContext, point, px};

const TABS: &str = "panel vertical-tabs";

const SEARCH_BOX: &str = "panel floating search-box";

/// With a page in the first tab, because a new browser has only a blank tab with the search box over it.
pub(super) fn open_vertical_tabs(cx: &mut TestAppContext) -> (Setup, &mut VisualTestContext) {
    let (setup, cx) = open_vertical_tabs_without_page(cx);
    load_page_in_blank_first_tab(cx);
    (setup, cx)
}

fn open_vertical_tabs_without_page(cx: &mut TestAppContext) -> (Setup, &mut VisualTestContext) {
    let folder = TemporaryFolder::new();
    write_config_from_template(&folder, "vertical-tabs");
    open_in(folder, cx)
}

/// What you type in the search box of `mod://new-tab` loads in that tab.
pub(super) fn load_page_in_blank_first_tab(cx: &mut VisualTestContext) {
    cx.simulate_input("start.example");
    press_keys("enter", cx);
}

#[gpui::test]
fn a_blank_tab_with_the_search_box_is_there_at_the_start_and_after_the_last_tab(
    cx: &mut TestAppContext,
) {
    let (setup, cx) = open_vertical_tabs_without_page(cx);
    assert!(cx.debug_bounds(SEARCH_BOX).is_some());
    assert!(setup.web.open_tabs().is_empty());
    // It loads there, and no other tab opens.
    load_page_in_blank_first_tab(cx);
    assert!(!is_floating_panel_open(cx));
    let tab = setup.web.open_tabs()[0];
    assert_eq!(setup.web.open_tabs(), [tab]);
    assert_eq!(
        setup.web.calls(tab).last().unwrap(),
        "load https://start.example"
    );
    setup.web.set_url(tab, "https://start.example/", cx);
    setup.web.reach(tab, "https://start.example/", cx);
    // After the last tab, there is a blank one again.
    press_keys("cmd-w", cx);
    assert!(setup.web.open_tabs().is_empty());
    assert!(cx.debug_bounds(SEARCH_BOX).is_some());
    // A visited page loads in it too, and Escape leaves it blank.
    cx.simulate_input("start");
    press_keys("down enter", cx);
    let tab = setup.web.open_tabs()[0];
    assert_eq!(setup.web.open_tabs(), [tab]);
    assert_eq!(
        setup.web.calls(tab).last().unwrap(),
        "load https://start.example/"
    );
    press_keys("cmd-w", cx);
    press_keys("escape", cx);
    assert!(!is_floating_panel_open(cx));
    assert!(setup.web.open_tabs().is_empty());
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

#[gpui::test]
fn the_address_above_the_tabs_opens_what_you_type(cx: &mut TestAppContext) {
    let (setup, cx) = open_vertical_tabs(cx);
    let tab = setup.web.open_tabs()[0];
    // With the keyboard, and then with the mouse.
    press_keys("cmd-l", cx);
    cx.simulate_input("example.com");
    press_keys("enter", cx);
    let last_call = |setup: &Setup| setup.web.calls(tab).last().unwrap().clone();
    assert_eq!(last_call(&setup), "load https://example.com");
    let middle = bounds_of(TABS, cx).center().x;
    click(point(middle, px(62.)), cx);
    watch_for(300, cx);
    cx.simulate_input("tallest mountain");
    press_keys("enter", cx);
    assert_eq!(
        last_call(&setup),
        "load https://duckduckgo.com/?q=tallest%20mountain"
    );
    assert_eq!(setup.web.open_tabs(), [tab]);
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

#[gpui::test]
fn the_buttons_above_the_tabs_work(cx: &mut TestAppContext) {
    let (setup, cx) = open_vertical_tabs(cx);
    let tab = setup.web.open_tabs()[0];
    setup.web.set_ways_to_go(tab, (true, true), cx);
    let before = setup.web.calls(tab).len();
    let right = f32::from(bounds_of(TABS, cx).size.width);
    for from_right in [88., 56., 24.] {
        click_in(TABS, right - from_right, 22., cx);
    }
    assert_eq!(
        setup.web.calls(tab)[before..],
        ["back", "forward", "reload"]
    );
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

#[gpui::test]
fn tabs_can_be_opened_shown_and_closed(cx: &mut TestAppContext) {
    const ICON: &str = "letter of https://example.com/first";
    let (setup, cx) = open_vertical_tabs(cx);
    let first = setup.web.open_tabs()[0];
    setup.web.set_url(first, "https://example.com/first", cx);
    // “New tab” is the row below the only tab.
    let row = bounds_of(ICON, cx).center();
    click(row + point(px(20.), px(38.)), cx);
    assert!(cx.debug_bounds(SEARCH_BOX).is_some());
    cx.simulate_input("second.example");
    press_keys("enter", cx);
    assert!(!is_floating_panel_open(cx));
    let second = newest_tab(&setup);
    assert_eq!(setup.find_shown_tab(cx), Some(second));
    click(bounds_of(ICON, cx).center(), cx);
    assert_eq!(setup.find_shown_tab(cx), Some(first));
    press_keys("cmd-w", cx);
    assert_eq!(setup.web.open_tabs(), [second]);
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

#[gpui::test]
fn the_search_box_finds_tabs_and_visited_pages(cx: &mut TestAppContext) {
    let (setup, cx) = open_vertical_tabs(cx);
    let tab = visit_two_pages_about_apples(&setup, cx);
    let search = |text: &str, keys: &str, cx: &mut VisualTestContext| {
        press_keys("cmd-t", cx);
        cx.simulate_input(text);
        press_keys(keys, cx);
        assert!(!is_floating_panel_open(cx));
    };
    // What was typed comes first, then the open tab.
    search("apple", "down enter", cx);
    assert_eq!(setup.find_shown_tab(cx), Some(tab));
    // The blank tab of the menu item “New Tab” has no page yet.
    assert_eq!(setup.web.open_tabs().len(), 1);
    // The tab on screen isn't offered, so now the visited page is next, and also the last one.
    for keys in ["down enter", "up enter"] {
        search("apple", keys, cx);
        assert_eq!(setup.web.open_tabs().len(), 2);
        let loaded = address_of_newest_tab(&setup);
        assert_eq!(loaded, format!("load {VISITED_PAGE}"));
        press_keys("cmd-w", cx);
        assert_eq!(setup.find_shown_tab(cx), Some(tab));
    }
    // From another tab, the page of the open tab is below it, to open without switching. In the
    // blank tab, it opens there.
    open_new_tabs(1, cx);
    search("apple", "down down enter", cx);
    assert_eq!(setup.web.open_tabs().len(), 2);
    let loaded = address_of_newest_tab(&setup);
    assert_eq!(loaded, "load https://apple.example/open");
    // Without any text, the tab that was on screen before is first.
    search("", "enter", cx);
    assert_eq!(setup.find_shown_tab(cx), Some(tab));
    search("apple", "enter", cx);
    let loaded = address_of_newest_tab(&setup);
    assert_eq!(loaded, "load https://duckduckgo.com/?q=apple");
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

#[gpui::test]
fn the_history_page_shows_searches_and_opens_visited_pages(cx: &mut TestAppContext) {
    const VISITED_ICON: &str = "letter of https://apple.example/visited";
    let (setup, cx) = open_vertical_tabs(cx);
    visit_two_pages_about_apples(&setup, cx);
    // Closes the search box over the blank tab.
    press_keys("escape", cx);
    assert!(cx.debug_bounds(VISITED_ICON).is_none());
    press_keys("cmd-y", cx);
    assert!(cx.debug_bounds(VISITED_ICON).is_some());
    let pages = bounds_of("pages", cx);
    let search_field = point(pages.center().x, pages.top() + px(112.));
    let search = |text: &str, cx: &mut VisualTestContext| {
        click(search_field, cx);
        press_keys("cmd-a", cx);
        cx.simulate_input(text);
        cx.run_until_parked();
    };
    search("pears", cx);
    assert!(cx.debug_bounds(VISITED_ICON).is_none());
    search("visited", cx);
    click(bounds_of(VISITED_ICON, cx).center(), cx);
    let opened = address_of_newest_tab(&setup);
    assert_eq!(opened, format!("load {VISITED_PAGE}"));
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

/// “Clear…” opens a menu, and each choice asks once more. Only the history goes with “Clear
/// history”.
#[gpui::test]
fn the_history_page_clears_history_cookies_or_all_website_data(cx: &mut TestAppContext) {
    const VISITED_ICON: &str = "letter of https://apple.example/visited";
    let (setup, cx) = open_vertical_tabs(cx);
    visit_two_pages_about_apples(&setup, cx);
    // Closes the search box over the blank tab.
    press_keys("escape", cx);
    press_keys("cmd-y", cx);
    let pages = bounds_of("pages", cx);
    let half_width = (f32::from(pages.size.width) - 48.).min(820.) / 2.;
    let right = f32::from(pages.center().x) + half_width;
    let click_at = |from_right: f32, from_top: f32, cx: &mut VisualTestContext| {
        click(
            point(px(right - from_right), pages.top() + px(from_top)),
            cx,
        );
        cx.run_until_parked();
    };
    // “Clear…”, a choice in its menu, and then the button that does it, where “Clear…” was.
    let clear = |choice: usize, cx: &mut VisualTestContext| {
        click_at(10., 58., cx);
        click_at(60., 96. + 36. * choice as f32, cx);
    };
    let confirm = |cx: &mut VisualTestContext| click_at(10., 58., cx);
    let website_data = setup.web.website_data.clone();
    clear(1, cx);
    assert!(website_data.cleared().is_empty());
    confirm(cx);
    assert_eq!(website_data.cleared(), [WebsiteData::Cookies]);
    website_data.finish(cx);
    clear(2, cx);
    confirm(cx);
    let both = [WebsiteData::Cookies, WebsiteData::Everything];
    assert_eq!(website_data.cleared(), both);
    website_data.finish(cx);
    assert!(cx.debug_bounds(VISITED_ICON).is_some());
    clear(0, cx);
    assert!(cx.debug_bounds(VISITED_ICON).is_some());
    confirm(cx);
    wait_until_saves_are_noticed(cx);
    assert!(cx.debug_bounds(VISITED_ICON).is_none());
    assert_eq!(website_data.cleared(), both);
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

#[gpui::test]
fn the_downloads_list_opens_by_itself_and_forgets_a_file(cx: &mut TestAppContext) {
    let (setup, cx) = open_vertical_tabs(cx);
    let tab = setup.web.open_tabs()[0];
    let url = "https://example.com/files/report.txt";
    let files = setup.web.files.clone();
    let id = files.send(tab, url, "report.txt", Some(20), cx);
    let file = setup.folder.path().join("home/Downloads/report.txt");
    save_as(Some(&file), &setup, cx);
    assert!(cx.debug_bounds(DOWNLOADS).is_some());
    files.finish(id, "twenty bytes of text", cx);
    wait_until_saves_are_noticed(cx);
    assert!(file.is_file());
    let with_file = bounds_of(DOWNLOADS, cx).size;
    press_in_only_row(0, cx);
    // Now it says that there are none, which is higher than one row.
    assert_ne!(bounds_of(DOWNLOADS, cx).size, with_file);
    assert!(file.is_file());
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

/// The app mod `downloads` and the component library use these by name, though they are the
/// user's.
#[gpui::test]
fn a_mod_that_others_use_can_be_missing(cx: &mut TestAppContext) {
    let (setup, cx) = open_vertical_tabs(cx);
    let tab = setup.web.open_tabs()[0];
    for name in ["downloads-list", "tab-opener"] {
        let mods = setup.folder.path().join("setup/configs/vertical-tabs/mods");
        std::fs::remove_dir_all(mods.join(name)).unwrap();
    }
    wait_until_saves_are_noticed(cx);
    let files = setup.web.files.clone();
    let id = files.send(tab, "https://example.com/a", "a.txt", None, cx);
    let file = setup.folder.path().join("home/Downloads/a.txt");
    save_as(Some(&file), &setup, cx);
    files.finish(id, "contents", cx);
    wait_until_saves_are_noticed(cx);
    press_keys("cmd-t", cx);
    cx.simulate_input("example");
    press_keys("enter", cx);
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 1, "{text}");
    for expected in [
        "downloads-list: not installed",
        "search-box: there is no mod \"tab-opener\"",
    ] {
        assert!(text.contains(expected), "{text}");
    }
    // The download went on.
    assert_eq!(std::fs::read_to_string(file).unwrap(), "contents");
}

#[gpui::test]
fn any_mod_can_be_turned_off_without_an_error(cx: &mut TestAppContext) {
    for template in ["vertical-tabs", "horizontal-tabs"] {
        let mut cx = cx.new_app();
        let folder = TemporaryFolder::new();
        write_config_from_template(&folder, template);
        let (setup, cx) = open_in(folder, &mut cx);
        let mods = setup
            .folder
            .path()
            .join(format!("setup/configs/{template}/mods"));
        let turn = |mod_id: &str, is_enabled: bool| {
            let file = format!("setup/configs/{template}/mods/{mod_id}/mod.json");
            let text = setup.folder.read(&file);
            let mut description: serde_json::Value = serde_json::from_str(&text).unwrap();
            description["enabled"] = is_enabled.into();
            setup.folder.write(&file, &description.to_string());
        };
        for folder in std::fs::read_dir(mods).unwrap().flatten() {
            let mod_id = folder.file_name().into_string().unwrap();
            turn(&mod_id, false);
            let (text, exit_code) = setup.ask_for_problems(cx);
            // That one is in a tab, which says so.
            let expected = u8::from(mod_id == "new-tab");
            assert_eq!(exit_code, expected, "{mod_id}: {text}");
            turn(&mod_id, true);
            let (text, exit_code) = setup.ask_for_problems(cx);
            assert_eq!(exit_code, 0, "{mod_id}: {text}");
        }
    }
}

#[gpui::test]
fn a_mod_in_a_tab_stops_when_it_is_turned_off(cx: &mut TestAppContext) {
    let (setup, cx) = open_vertical_tabs(cx);
    press_keys("cmd-y", cx);
    let page = "setup/configs/vertical-tabs/mods/history-page/mod.json";
    let before = setup.folder.read(page);
    let off = before.replacen('{', r#"{ "enabled": false,"#, 1);
    setup.folder.write(page, &off);
    let (text, _) = setup.ask_for_problems(cx);
    assert!(
        text.contains("\"history-page\" is turned off. To turn it on"),
        "{text}"
    );
    assert!(!text.contains("mods/history-page\n"), "{text}");
    setup.folder.write(page, &before);
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}
