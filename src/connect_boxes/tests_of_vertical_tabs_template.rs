//! Whether the basics of `templates/vertical-tabs/` work, in a config that is a copy of it: its layout, its shortcuts and its own
//! mods. How its panel slides in and what its menus do is tested beside the same things of other
//! configs, in tests_of_floating_panels.rs, tests_of_core_actions.rs and tests_of_test_config.rs.

use super::{tests::*, tests_of_floating_panels::*, tests_of_test_config::*};
use crate::{
    browser::{LinkPress, WebsiteData},
    styled_components_for_mods::is_text_field_focused,
    tabs::TabId,
    temporary_folder::TemporaryFolder,
};
use gpui::{
    Hsla, Modifiers, MouseButton, Pixels, Point, ScaledPixels, TestAppContext, VisualTestContext,
    point, px,
};
use std::time::Duration;

const TABS: &str = "panel vertical-tabs";

pub(super) const SEARCH_BOX: &str = "panel floating search-box";

/// With a page in the first tab, because a new browser has no tab, only the search box.
pub(super) fn open_vertical_tabs(cx: &mut TestAppContext) -> (Setup, &mut VisualTestContext) {
    let (setup, cx) = open_vertical_tabs_without_tabs(cx);
    open_first_tab_from_search_box(cx);
    (setup, cx)
}

pub(super) fn open_vertical_tabs_without_tabs(
    cx: &mut TestAppContext,
) -> (Setup, &mut VisualTestContext) {
    let folder = TemporaryFolder::new();
    write_config_from_template(&folder, "vertical-tabs");
    open_in(folder, cx)
}

pub(super) fn open_first_tab_from_search_box(cx: &mut VisualTestContext) {
    cx.simulate_input("start.example");
    press_keys("enter", cx);
}

/// Cmd+T, and New Tab, ask what to open.
fn open_tab_from_search_box(address: &str, cx: &mut VisualTestContext) {
    press_keys("cmd-t", cx);
    cx.simulate_input(address);
    press_keys("enter", cx);
}

/// The first tab has a page about apples, and had another one before. A newer tab is on screen.
fn visit_two_pages_about_apples_in_vertical_tabs(
    setup: &Setup,
    cx: &mut VisualTestContext,
) -> TabId {
    let tab = setup.web.open_tabs()[0];
    for url in [VISITED_PAGE, "https://apple.example/open"] {
        setup.web.set_url(tab, url, cx);
        setup.web.reach(tab, url, cx);
    }
    open_tab_from_search_box("other.example", cx);
    assert_ne!(setup.find_shown_tab(cx), Some(tab));
    tab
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
    // “New tab” is the row above the tabs that aren't pinned, as in Arc.
    let row = bounds_of(ICON, cx).center();
    click(row + point(px(20.), px(-37.)), cx);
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
    let tab = visit_two_pages_about_apples_in_vertical_tabs(&setup, cx);
    let search = |text: &str, keys: &str, cx: &mut VisualTestContext| {
        press_keys("cmd-t", cx);
        cx.simulate_input(text);
        press_keys(keys, cx);
        assert!(!is_floating_panel_open(cx));
    };
    // What was typed comes first, then the open tab.
    search("apple", "down enter", cx);
    assert_eq!(setup.find_shown_tab(cx), Some(tab));
    assert_eq!(setup.web.open_tabs().len(), 2);
    // The tab on screen isn't offered, so now the visited page is next, and also the last one.
    for keys in ["down enter", "up enter"] {
        search("apple", keys, cx);
        assert_eq!(setup.web.open_tabs().len(), 3);
        let loaded = address_of_newest_tab(&setup);
        assert_eq!(loaded, format!("load {VISITED_PAGE}"));
        press_keys("cmd-w", cx);
        assert_eq!(setup.find_shown_tab(cx), Some(tab));
    }
    // From another tab, the page of the open tab is below it, to open without switching.
    open_tab_from_search_box("third.example", cx);
    let before = setup.web.open_tabs().len();
    search("apple", "down down enter", cx);
    assert_eq!(setup.web.open_tabs().len(), before + 1);
    let loaded = address_of_newest_tab(&setup);
    assert_eq!(loaded, "load https://apple.example/open");
    press_keys("cmd-w", cx);
    press_keys("cmd-w", cx);
    assert_eq!(setup.find_shown_tab(cx), Some(tab));
    // Without any text, the tab that was on screen before is first.
    let before = newest_tab(&setup);
    search("", "enter", cx);
    assert_eq!(setup.find_shown_tab(cx), Some(before));
    search("apple", "enter", cx);
    let loaded = address_of_newest_tab(&setup);
    assert_eq!(loaded, "load https://duckduckgo.com/?q=apple");
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

#[gpui::test]
fn the_history_page_shows_searches_and_opens_visited_pages(cx: &mut TestAppContext) {
    const VISITED_ICON: &str = "letter of https://apple.example/visited";
    let (setup, cx) = open_vertical_tabs(cx);
    visit_two_pages_about_apples_in_vertical_tabs(&setup, cx);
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
    visit_two_pages_about_apples_in_vertical_tabs(&setup, cx);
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
fn any_mod_but_the_one_with_the_window_buttons_can_be_turned_off_without_an_error(
    cx: &mut TestAppContext,
) {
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
            // That one is in a tab, which says so. The window has no buttons without the
            // one with the tabs.
            let has_the_buttons = ["vertical-tabs", "horizontal-tabs"].contains(&mod_id.as_str());
            let expected = u8::from(mod_id == "new-tab" || has_the_buttons);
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

#[gpui::test]
#[should_panic(expected = "not implemented")]
fn the_frame_moves_the_window_with_the_tabs_hidden(cx: &mut TestAppContext) {
    let (_setup, cx) = open_vertical_tabs(cx);
    press_keys("cmd-s", cx);
    let top = bounds_of("panel frame-top", cx);
    drag_to(top.center(), top.center() + point(px(9.), px(9.)), cx);
}

/// A plain click on a link that the website made to open in a new tab opens it in a glance, as
/// a Shift-click on any link does. Cmd-click still opens a tab in the background. How the card
/// works is tested with the checklist's copy of the mods, in `a_link_is_glanced_at`.
#[gpui::test]
fn a_link_for_a_new_tab_opens_in_a_glance(cx: &mut TestAppContext) {
    let (setup, cx) = open_vertical_tabs(cx);
    let page = setup.find_shown_tab(cx).expect("a tab should be shown");
    assert_eq!(setup.web.corner_radius_of(page), 10.);
    let click = |modifiers: Modifiers, wants_new_tab: bool, cx: &mut VisualTestContext| {
        let press = LinkPress {
            url: "https://example.com/?new-tab-link".into(),
            modifiers,
            mouse_button: Some(MouseButton::Left),
            wants_new_tab,
        };
        setup.web.press_link(page, press, cx);
        cx.executor().advance_clock(Duration::from_millis(400));
        cx.run_until_parked();
    };
    let find_card = |cx: &mut VisualTestContext| {
        let name = format!("page of tab {}", newest_tab(&setup));
        cx.debug_bounds(Box::leak(name.into_boxed_str()))
    };

    click(Modifiers::default(), true, cx);
    assert!(find_card(cx).is_some(), "a new-tab link should open in a glance");
    press_keys("escape", cx);
    assert_eq!(setup.web.open_tabs(), [page]);

    click(Modifiers::shift(), false, cx);
    assert!(find_card(cx).is_some(), "a Shift-click should open a glance");
    press_keys("escape", cx);

    // `tab-organizer` opens it in the background.
    click(Modifiers::command(), true, cx);
    assert!(find_card(cx).is_none());
    assert_eq!(setup.web.open_tabs().len(), 2);
    assert_eq!(setup.find_shown_tab(cx), Some(page));
    click(Modifiers::default(), false, cx);
    assert!(find_card(cx).is_none());
    let followed = "follow https://example.com/?new-tab-link";
    assert_eq!(setup.web.calls(page).last().unwrap(), followed);
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

/// `tab-organizer` leaves a tab with `isLeftOutOfTabLists` out of the list, and Ctrl+Tab and
/// closing a tab skip it. A tab with only a `hiddenTabKind` is an ordinary tab of the list.
#[gpui::test]
fn a_tab_left_out_of_tab_lists_is_skipped_by_the_list_ctrl_tab_and_closing(
    cx: &mut TestAppContext,
) {
    // Named before `glance`, so that it is asked first.
    let opener_of_left_out_tabs = r#"export default { decisions: {
      "link.onPressDecision"({ url }) {
        if (url.includes("left-out")) return { where: "backgroundTab", url, newTabIsLeftOutOfTabLists: true };
        if (url.includes("only-kind")) return { where: "backgroundTab", url, newHiddenTabKind: "only-kind" };
      },
    } };"#;
    let folder = TemporaryFolder::new();
    write_config_from_template(&folder, "vertical-tabs");
    write_mod_of_kind(&folder, "data", "a-left-out-tab", opener_of_left_out_tabs);
    let (setup, cx) = open_in(folder, cx);
    open_first_tab_from_search_box(cx);
    let first = setup.web.open_tabs()[0];
    setup.web.set_url(first, "https://first.example/", cx);
    open_tab_from_search_box("last.example", cx);
    let last = newest_tab(&setup);
    setup.web.set_url(last, "https://last.example/", cx);
    press_keys("ctrl-tab", cx);
    assert_eq!(setup.find_shown_tab(cx), Some(first));

    let mut open_from_first = |url: &str, cx: &mut VisualTestContext| {
        let press = LinkPress {
            url: url.into(),
            modifiers: Modifiers::default(),
            mouse_button: Some(MouseButton::Left),
            wants_new_tab: false,
        };
        setup.web.press_link(first, press, cx);
        wait_until_saves_are_noticed(cx);
        let tab = newest_tab(&setup);
        setup.web.set_url(tab, url, cx);
        wait_until_saves_are_noticed(cx);
        tab
    };
    // Each goes below `first` and the tabs opened from it before, so the order is first, left
    // out, only a kind, last.
    let left_out = open_from_first("https://left-out.example/", cx);
    let only_kind = open_from_first("https://only-kind.example/", cx);
    assert_eq!(setup.web.open_tabs().len(), 4);
    assert!(find_site_icon("https://only-kind.example/", cx).is_some());
    assert!(find_site_icon("https://left-out.example/", cx).is_none());

    press_keys("ctrl-tab", cx);
    assert_eq!(setup.find_shown_tab(cx), Some(only_kind));
    press_keys("ctrl-shift-tab", cx);
    assert_eq!(setup.find_shown_tab(cx), Some(first));
    press_keys("ctrl-shift-tab", cx);
    assert_eq!(setup.find_shown_tab(cx), Some(last));

    // The tab after `last` is `first`, and the left-out tab was never viewed.
    press_keys("cmd-w", cx);
    assert_ne!(setup.find_shown_tab(cx), Some(left_out));
    assert!(setup.web.is_open(left_out));
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

#[gpui::test]
#[should_panic(expected = "not implemented")]
fn the_frame_beside_the_tabs_moves_the_window_with_the_tabs_hidden(cx: &mut TestAppContext) {
    let (_setup, cx) = open_vertical_tabs(cx);
    press_keys("cmd-s", cx);
    let left = bounds_of("panel frame-left", cx);
    drag_to(left.center(), left.center() + point(px(9.), px(9.)), cx);
}

/// As in Arc. The checklist's own list has the same rows, in tests_of_test_config.rs.
#[gpui::test]
fn pins_keep_their_page_and_stay_when_closed(cx: &mut TestAppContext) {
    let (setup, cx) = open_vertical_tabs(cx);
    let tab = setup.web.open_tabs()[0];
    let (pinned_page, other_page) = ("https://example.com/home", "https://example.com/away");
    setup.web.set_url(tab, pinned_page, cx);
    // After Rename, Reload and Duplicate.
    let (move_to_favorites, move_to_pinned) = (3, 4);
    let row = find_site_icon(pinned_page, cx).unwrap();
    choose_in_menu(move_to_pinned, 60., f32::from(row.center().y) + 18., cx);
    // Above the line, and “New tab” below it.
    let pinned_row = find_site_icon(pinned_page, cx).unwrap();
    assert!(pinned_row.origin.y < row.origin.y, "{pinned_row:?} {row:?}");

    // "icon / title", with the icon of the page that it is on, where the icon was.
    setup.web.set_url(tab, other_page, cx);
    let icon = find_site_icon(other_page, cx).unwrap();
    assert_eq!(icon.origin, pinned_row.origin);
    assert!(find_site_icon(pinned_page, cx).is_none());
    // "−" shows only while the mouse is over the row, also on the row on screen.
    let (title, close) = (
        icon.center() + point(px(80.), px(0.)),
        point(right_of_rows(cx) - px(18.), icon.center().y),
    );
    move_mouse(icon.center() + point(px(0.), px(60.)), cx);
    assert!(!is_close_mark_shown(cx));
    move_mouse(title, cx);
    assert!(is_close_mark_shown(cx));
    assert_eq!(
        color_under(icon.origin - point(px(5.), px(0.)), cx),
        color_under(title, cx)
    );
    // Over the icon, the left of the row darkens, "−" goes, and "Back to Pinned URL" shows. A
    // click there goes back to the pinned page, and drags nothing.
    move_mouse(icon.center(), cx);
    assert!(!is_close_mark_shown(cx));
    assert_ne!(
        color_under(icon.origin - point(px(5.), px(0.)), cx),
        color_under(title, cx)
    );
    click(icon.center(), cx);
    wait_until_saves_are_noticed(cx);
    assert_eq!(
        setup.web.calls(tab).last().unwrap(),
        &format!("load {pinned_page}")
    );
    setup.web.set_url(tab, pinned_page, cx);
    assert!(find_site_icon(other_page, cx).is_none());
    assert_nothing_is_dragged_after_click(pinned_page, icon.center(), cx);

    // "−" closes it, and its row stays. So does Cmd+W.
    move_mouse(title, cx);
    click(close, cx);
    wait_until_saves_are_noticed(cx);
    assert!(setup.web.open_tabs().is_empty());
    assert_nothing_is_dragged_after_click(pinned_page, close, cx);
    press_keys("escape", cx);
    click(title, cx);
    wait_until_saves_are_noticed(cx);
    assert_eq!(setup.web.open_tabs().len(), 1);
    press_keys("cmd-w", cx);
    wait_until_saves_are_noticed(cx);
    assert!(setup.web.open_tabs().is_empty());
    press_keys("escape", cx);

    // A click opens its pinned page again.
    let closed = find_site_icon(pinned_page, cx).expect("the closed pin");
    click(closed.center() + point(px(40.), px(0.)), cx);
    wait_until_saves_are_noticed(cx);
    let reopened = newest_tab(&setup);
    assert_eq!(setup.web.calls(reopened)[0], format!("load {pinned_page}"));
    assert_eq!(setup.find_shown_tab(cx), Some(reopened));

    // A favorite on screen that left its page goes back when it is clicked.
    choose_in_menu(
        move_to_favorites,
        60.,
        f32::from(closed.center().y) + 18.,
        cx,
    );
    setup.web.set_url(reopened, other_page, cx);
    click(find_site_icon(other_page, cx).unwrap().center(), cx);
    wait_until_saves_are_noticed(cx);
    assert_eq!(
        setup.web.calls(reopened).last().unwrap(),
        &format!("load {pinned_page}")
    );
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

/// A pin never vanishes, moves or looks like a normal tab for a moment while it closes with "−"
/// and opens again. The list is checked after each single step that the browser takes, because
/// a check of how it ends would miss a row that is wrong for only one frame.
#[gpui::test]
fn a_pin_stays_in_its_place_at_every_step_while_it_closes_and_opens_again(cx: &mut TestAppContext) {
    let (setup, cx) = open_vertical_tabs(cx);
    let tab = setup.web.open_tabs()[0];
    // Where a new tab is in the fake browser, also before it reaches the page that it loads.
    let pinned_page = "https://example.com/";
    setup.web.set_url(tab, pinned_page, cx);
    let move_to_pinned = 4;
    let row = find_site_icon(pinned_page, cx).unwrap();
    choose_in_menu(move_to_pinned, 60., f32::from(row.center().y) + 18., cx);
    wait_until_saves_are_noticed(cx);
    let pinned_row = find_site_icon(pinned_page, cx).unwrap();
    let (title, close) = (
        pinned_row.center() + point(px(80.), px(0.)),
        point(right_of_rows(cx) - px(18.), pinned_row.center().y),
    );
    // A normal row of the same page would be drawn after it, and be found instead.
    let is_in_its_place =
        |cx: &mut VisualTestContext| find_site_icon(pinned_page, cx) == Some(pinned_row);

    move_mouse(title, cx);
    click_without_waiting(close, cx);
    assert_at_every_step_until_saves_are_noticed("closing", is_in_its_place, cx);
    assert!(setup.web.open_tabs().is_empty());

    // The search box shows when no tab is left.
    press_keys("escape", cx);
    click_without_waiting(title, cx);
    assert_at_every_step_until_saves_are_noticed("opening", is_in_its_place, cx);
    assert_eq!(setup.web.open_tabs().len(), 1);
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

/// A click, after which nothing has run yet. `click` waits until everything has.
fn click_without_waiting(at: Point<Pixels>, cx: &mut VisualTestContext) {
    let (button, modifiers) = (MouseButton::Left, Modifiers::default());
    let down = gpui::MouseDownEvent {
        position: at,
        modifiers,
        button,
        click_count: 1,
        first_mouse: false,
    };
    let up = gpui::MouseUpEvent {
        position: at,
        modifiers,
        button,
        click_count: 1,
    };
    cx.update(|window, cx| {
        window.dispatch_event(gpui::PlatformInput::MouseDown(down), cx);
        window.dispatch_event(gpui::PlatformInput::MouseUp(up), cx);
    });
}

/// Runs what waits, one task at a time, as `wait_until_saves_are_noticed` does, and checks the
/// window after each, as it was drawn then.
fn assert_at_every_step_until_saves_are_noticed(
    doing: &str,
    is_right: impl Fn(&mut VisualTestContext) -> bool,
    cx: &mut VisualTestContext,
) {
    let mut step = 0;
    for _ in 0..3 {
        loop {
            assert!(is_right(cx), "wrong after step {step} of {doing}");
            if !cx.executor().tick() {
                break;
            }
            step += 1;
        }
        cx.executor()
            .advance_clock(crate::live_reload::TIME_BETWEEN_LOOKS);
    }
    cx.run_until_parked();
    assert!(is_right(cx), "wrong at the end of {doing}");
}

/// A double-click or Rename in the menu makes the title of a tab or folder a text field, and the
/// name stays when the pin's page changes and when it is closed. The checklist's own list does the
/// same, in tests_of_test_config.rs.
#[gpui::test]
fn tabs_and_folders_are_renamed_with_a_double_click_or_the_menu(cx: &mut TestAppContext) {
    let (setup, cx) = open_vertical_tabs(cx);
    let tab = setup.web.open_tabs()[0];
    let (page, other_page) = ("https://example.com/home", "https://example.com/away");
    setup.web.set_url(tab, page, cx);
    let is_typing =
        |cx: &mut VisualTestContext| cx.update(|window, _| is_text_field_focused(window));

    // A normal row. The double-click drags nothing, also after the name is kept.
    let title = find_site_icon(page, cx).unwrap().center() + point(px(60.), px(0.));
    double_click(title, cx);
    assert!(is_typing(cx));
    assert_nothing_is_dragged_after_click(page, title, cx);
    press_keys("cmd-a", cx);
    cx.simulate_input("Mine");
    press_keys("enter", cx);
    wait_until_saves_are_noticed(cx);
    assert!(!is_typing(cx));
    assert_nothing_is_dragged_after_click(page, title, cx);

    // A pin keeps it when its page changes. Escape keeps what it had.
    let move_to_pinned = 4;
    choose_in_menu(move_to_pinned, 60., f32::from(title.y) + 18., cx);
    setup.web.set_url(tab, other_page, cx);
    let pinned = find_site_icon(other_page, cx).unwrap();
    let rename = 0;
    choose_in_menu(rename, 60., f32::from(pinned.center().y) + 18., cx);
    assert!(is_typing(cx));
    cx.simulate_input("Not this");
    press_keys("escape", cx);
    assert!(!is_typing(cx));
    let pinned_title = pinned.center() + point(px(80.), px(0.));
    double_click(pinned_title, cx);
    assert!(is_typing(cx));
    assert_nothing_is_dragged_after_click(other_page, pinned_title, cx);
    press_keys("escape", cx);

    // A folder, by its double-click. It stays open.
    let tabs = bounds_of(TABS, cx);
    click(point(tabs.left() + px(24.), tabs.bottom() - px(22.)), cx);
    wait_until_saves_are_noticed(cx);
    press_keys("enter", cx);
    wait_until_saves_are_noticed(cx);
    let folder = point(px(60.), pinned.center().y);
    double_click(folder, cx);
    assert!(is_typing(cx));
    press_keys("cmd-a", cx);
    cx.simulate_input("Work");
    // A click elsewhere, such as on the page, keeps it.
    click(bounds_of("pages", cx).center(), cx);
    wait_until_saves_are_noticed(cx);
    assert!(!is_typing(cx));

    // Another tab's name is taken away again with an empty one.
    open_tab_from_search_box("other.example", cx);
    let (other_tab, other_url) = (newest_tab(&setup), "https://other.example/");
    setup.web.set_url(other_tab, other_url, cx);
    let other_row = find_site_icon(other_url, cx).unwrap().center() + point(px(60.), px(0.));
    double_click(other_row, cx);
    cx.simulate_input("Temporary");
    press_keys("enter", cx);
    wait_until_saves_are_noticed(cx);
    double_click(other_row, cx);
    press_keys("cmd-a backspace enter", cx);
    wait_until_saves_are_noticed(cx);

    // Closed, the pin keeps its name.
    click(
        find_site_icon(other_page, cx).unwrap().center() + point(px(80.), px(0.)),
        cx,
    );
    assert_eq!(setup.find_shown_tab(cx), Some(tab));
    press_keys("cmd-w", cx);
    wait_until_saves_are_noticed(cx);
    assert!(!setup.web.is_open(tab));
    assert_eq!(setup.ask_for_problems(cx).1, 0);
    // As `read_from`, which also wants a config without problems. Without the list, it has some.
    let read = r#"this.seen = readFromDataMod("tab-organizer", "items").data;"#;
    let view = test_mod(read, "report(this.seen);");
    setup.write_mod(
        "vertical-tabs",
        &format!("import {{ readFromDataMod }} from \"core/data\";\n{view}"),
    );
    wait_until_saves_are_noticed(cx);
    let items = setup.click_and_get_report(cx);
    let find = |id: String| {
        items
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["id"] == id)
            .cloned()
    };
    let pin = find(tab.to_string()).expect("the closed pin");
    assert_eq!(
        (pin["name"].as_str(), &pin["isOpen"]),
        (Some("Mine"), &false.into()),
        "{items}"
    );
    assert!(
        items
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item["name"] == "Work"),
        "{items}"
    );
    let other = find(other_tab.to_string()).expect("the other tab");
    assert!(other["name"].is_null(), "{items}");
}

fn move_mouse(to: Point<Pixels>, cx: &mut VisualTestContext) {
    cx.simulate_mouse_move(to, None, Modifiers::default());
    cx.run_until_parked();
}

/// The right edge of the rows, inside the margin of the list.
fn right_of_rows(cx: &mut VisualTestContext) -> Pixels {
    bounds_of(TABS, cx).right() - px(10.)
}

/// Whether the "−" of a pin is drawn: a dash of 14 × 2.
fn is_close_mark_shown(cx: &mut VisualTestContext) -> bool {
    cx.update(|window, _| {
        let scale = window.scale_factor();
        let is_near = |length: ScaledPixels, wanted: f32| (length.0 - wanted * scale).abs() < 0.5;
        window.painted_quads().iter().any(|quad| {
            is_near(quad.bounds.size.width, 14.)
                && is_near(quad.bounds.size.height, 2.)
                && !quad.background.is_transparent()
        })
    })
}

/// The colour on top of everything else at a point of the window, as it was last drawn.
fn color_under(at: Point<Pixels>, cx: &mut VisualTestContext) -> Hsla {
    let in_tabs = at - bounds_of(TABS, cx).origin;
    color_at(TABS, f32::from(in_tabs.x), f32::from(in_tabs.y), cx)
}

/// A click on a part of a row mustn't leave the row held: then it would follow the mouse, and
/// move where the button next goes up. The row of `url` stays where it is.
pub(super) fn assert_nothing_is_dragged_after_click(
    url: &str,
    clicked: Point<Pixels>,
    cx: &mut VisualTestContext,
) {
    let before = find_site_icon(url, cx).expect("the row");
    for down in [10., 20., 30., 40.] {
        move_mouse(clicked + point(px(0.), px(down)), cx);
    }
    assert_eq!(find_site_icon(url, cx), Some(before), "the row was dragged");
    let none = Modifiers::default();
    cx.simulate_mouse_up(clicked + point(px(0.), px(40.)), MouseButton::Left, none);
    cx.run_until_parked();
    wait_until_saves_are_noticed(cx);
    assert_eq!(
        find_site_icon(url, cx),
        Some(before),
        "the row was dropped somewhere else"
    );
}
