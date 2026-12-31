//! Does every step of the checklist in `test-config/`, which people can also try by hand
//! with `./open-test-config.sh`. Each test has the name of its step. It looks at the
//! browser itself, and then at whether the checklist says the same.

use super::{
    tests::*,
    tests_of_floating_panels::*,
    tests_of_how_to_modify_browser::*,
    tests_of_full_page_access::{
        answer_full_page_access_dialog, request_full_access, run_script, take_screenshot,
    },
    tests_of_page_tools::{
        answer_dialog, ask as ask_about_pages, call, list_tabs, request_pattern,
        secret_of_newest_shell, send,
    },
    tests_of_shortcuts::*,
    tests_of_terminals::{has_keyboard, is_shown},
    tests_of_vertical_tabs_template::*,
};
use crate::{
    browser::{LinkPress, PageEvent, WebsiteData},
    fake_web_engine::make_icon_file,
    mod_list_window::read_open_mod_list,
    page_questions::{Asks, Devices, PageQuestion, TextDialog, WaitingAnswer},
    site_icons::{PageIconEvent, SiteIconNow, look_up_icon},
    styled_components_for_mods::is_text_field_focused,
    tabs::TabId,
    temporary_folder::TemporaryFolder,
    terminals::test_utilities_for_terminals::FakeShell,
    theme::Appearance,
};
use gpui::{
    AnyWindowHandle, Bounds, Hsla, Modifiers, MouseButton, NavigationDirection, OwnedMenuItem, Pixels, Point, Rgba,
    TestAppContext, VisualTestContext, point, px, size,
};
use gpui_component::ActiveTheme as _;
use serde_json::Value;
use std::{
    cell::RefCell,
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    process::Command,
    rc::Rc,
    time::Duration,
};
use uuid::Uuid;

const CHECKLIST: &str = "panel checklist-panel";

/// From a copy, because the browser writes into it.
/// Without unloading tabs, because most tests count pages to know how many tabs there are.
fn open_test_config(cx: &mut TestAppContext) -> (Setup, &mut VisualTestContext) {
    open_test_config_that_may_unload_tabs(false, cx)
}

/// With `may_unload_tabs`, the `settings.json` of the test config is used as it is.
fn open_test_config_that_may_unload_tabs(
    may_unload_tabs: bool,
    cx: &mut TestAppContext,
) -> (Setup, &mut VisualTestContext) {
    open_test_config_in_folder(TemporaryFolder::new(), may_unload_tabs, cx)
}

/// With what is in the folder already, such as [`TERMINALS_NOT_ALLOWED`].
fn open_test_config_in(
    folder: TemporaryFolder,
    cx: &mut TestAppContext,
) -> (Setup, &mut VisualTestContext) {
    open_test_config_in_folder(folder, false, cx)
}

fn open_test_config_in_folder(
    folder: TemporaryFolder,
    may_unload_tabs: bool,
    cx: &mut TestAppContext,
) -> (Setup, &mut VisualTestContext) {
    let config = Path::new(env!("CARGO_MANIFEST_DIR")).join("test-config");
    let copy = |file: &Path| {
        let relative = file.strip_prefix(&config).unwrap();
        let copy = folder.path().join("setup").join(relative);
        fs::create_dir_all(copy.parent().unwrap()).unwrap();
        fs::copy(file, copy).unwrap();
    };
    copy(&config.join("settings.json"));
    let mut folders = vec![config.join("configs")];
    while let Some(next) = folders.pop() {
        for path in fs::read_dir(next).unwrap() {
            let path = path.unwrap().path();
            match path.is_dir() {
                true => folders.push(path),
                false => copy(&path),
            }
        }
    }
    if !may_unload_tabs {
        let settings = folder.read("setup/settings.json");
        let mut settings: Value = serde_json::from_str(&settings).unwrap();
        settings["tabs"] = serde_json::json!({
            "unloadTabsNotShownForMinutes": null, "maximumLoadedTabs": null,
        });
        folder.write("setup/settings.json", &settings.to_string());
    }
    open_in(folder, cx)
}

fn press_open_test_page(setup: &Setup, cx: &mut VisualTestContext) -> TabId {
    click_in(CHECKLIST, 60., 52., cx);
    newest_tab(setup)
}

fn press_open_two_tabs(cx: &mut VisualTestContext) {
    click_in(CHECKLIST, 190., 52., cx);
}

/// With the start page, like the row “New tab” in the list. Cmd+T asks what to open.
pub(super) fn open_new_tabs(count: usize, cx: &mut VisualTestContext) {
    for _ in 0..count {
        choose_menu_item("Tabs", "New Tab", cx);
    }
}

pub(super) fn newest_tab(setup: &Setup) -> TabId {
    *setup.web.open_tabs().last().unwrap()
}

fn press_link(setup: &Setup, tab: TabId, url: &str, cx: &mut VisualTestContext) {
    let press = LinkPress {
        url: url.into(),
        modifiers: Modifiers::default(),
        mouse_button: Some(MouseButton::Left),
        wants_new_tab: false,
    };
    setup.web.press_link(tab, press, cx);
}

/// Reads from a data mod, by putting a view of ours in the place of the tabs. So do this last.
pub(super) fn read_from(
    data_mod: &str,
    query: &str,
    setup: &Setup,
    cx: &mut VisualTestContext,
) -> Value {
    let view = format!(
        "import {{ readFromDataMod }} from \"core/data\";\n{}",
        test_mod(
            &format!(r#"this.seen = readFromDataMod("{data_mod}", "{query}").data;"#),
            "report(this.seen);",
        )
    );
    setup.write_mod("vertical-tabs", &view);
    wait_until_saves_are_noticed(cx);
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 0, "{text}");
    setup.click_and_get_report(cx)
}

/// The names of the steps that the checklist says worked. None may have gone wrong.
fn read_ticked_steps(setup: &Setup, cx: &mut VisualTestContext) -> Vec<String> {
    let steps = read_from("hooks-checklist", "steps", setup, cx);
    let tried = steps.as_array().unwrap().iter();
    let tried = tried.filter(|step| !step["result"].is_null());
    tried
        .map(|step| {
            assert_eq!(step["result"]["worked"], true, "{step}");
            step["id"].as_str().unwrap().to_string()
        })
        .collect()
}

/// Only these steps were done, besides the one that needs nothing.
fn assert_ticked(expected: &[&str], setup: &Setup, cx: &mut VisualTestContext) {
    let mut all = vec!["browser_start_is_heard"];
    all.extend(expected);
    assert_eq!(read_ticked_steps(setup, cx), all);
}

/// The colour on top of everything else there, as it was last drawn.
pub(super) fn color_at(panel: &'static str, x: f32, y: f32, cx: &mut VisualTestContext) -> Hsla {
    let at = bounds_of(panel, cx).origin + point(px(x), px(y));
    cx.update(|window, _| {
        let at = at.scale(window.scale_factor());
        let quads = window.painted_quads();
        let mut quads = quads.iter().filter(|quad| quad.bounds.contains(&at));
        let seen = quads.rfind(|quad| !quad.background.is_transparent());
        seen.unwrap().background.as_solid().unwrap()
    })
}

const ORDINARY_LINK: &str = "https://example.com/?ordinary-link";
const NEW_TAB_LINK: &str = "https://example.com/?new-tab-link";
const TEST_PAGE: &str = "an_opened_tab_is_heard";

#[gpui::test]
fn browser_start_is_heard(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    assert_ticked(&[], &setup, cx);
}

#[gpui::test]
fn an_opened_tab_is_heard(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let before = setup.web.open_tabs().len();
    let page = press_open_test_page(&setup, cx);
    assert_eq!(setup.web.open_tabs().len(), before + 1);
    assert!(address_of_newest_tab(&setup).contains("Ordinary%20link"));
    assert_eq!(setup.find_shown_tab(cx), Some(page));
    assert_ticked(&[TEST_PAGE], &setup, cx);
}

#[gpui::test]
fn a_shown_tab_is_heard(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let first = setup.web.open_tabs()[0];
    press_open_test_page(&setup, cx);
    click_in("panel vertical-tabs", 60., middle_of_row(0), cx);
    assert_eq!(setup.find_shown_tab(cx), Some(first));
    assert_ticked(&[TEST_PAGE, "a_shown_tab_is_heard"], &setup, cx);
}

#[gpui::test]
fn a_closed_tab_is_heard(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let before = setup.web.open_tabs();
    open_new_tabs(1, cx);
    press_keys("cmd-w", cx);
    cx.run_until_parked();
    assert_eq!(setup.web.open_tabs(), before);
    assert_ticked(&["a_closed_tab_is_heard"], &setup, cx);
}

#[gpui::test]
fn an_unloaded_tab_is_heard(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config_that_may_unload_tabs(true, cx);
    let page = press_open_test_page(&setup, cx);
    open_new_tabs(3, cx);
    // Only 3 may keep their page, and the test page was shown before the 3 new ones.
    assert!(!setup.web.is_open(page));
    assert_eq!(setup.web.open_tabs().len(), 3);
    // Then the test page is next, and comes back where it was.
    for _ in 0..3 {
        press_keys("cmd-w", cx);
    }
    let calls = setup.web.calls(page);
    assert!(calls[0].starts_with("restore "), "{calls:?}");
    let closed = "a_closed_tab_is_heard";
    assert_ticked(&[TEST_PAGE, closed, "an_unloaded_tab_is_heard"], &setup, cx);
}

#[gpui::test]
fn a_tab_playing_a_video_stays_loaded(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config_that_may_unload_tabs(true, cx);
    let page = press_open_test_page(&setup, cx);
    setup.web.set_playing_video_or_audio(page, true);
    open_new_tabs(3, cx);
    assert!(setup.web.is_open(page));
    // Once it is paused, the next look unloads it.
    setup.web.set_playing_video_or_audio(page, false);
    open_new_tabs(1, cx);
    assert!(!setup.web.is_open(page));
}

#[gpui::test]
fn a_pressed_link_is_heard(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let page = press_open_test_page(&setup, cx);
    press_link(&setup, page, ORDINARY_LINK, cx);
    let last_call = setup.web.calls(page).pop().unwrap();
    assert_eq!(last_call, format!("follow {ORDINARY_LINK}"));
    assert_ticked(&[TEST_PAGE, "a_pressed_link_is_heard"], &setup, cx);
}

#[gpui::test]
fn a_new_address_is_heard(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let page = press_open_test_page(&setup, cx);
    setup.web.reach(page, ORDINARY_LINK, cx);
    assert_ticked(&[TEST_PAGE, "a_new_address_is_heard"], &setup, cx);
}

#[gpui::test]
fn a_loaded_page_is_heard(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let tab = press_open_test_page(&setup, cx);
    let url = ORDINARY_LINK.to_string();
    let took = Duration::from_millis(250);
    setup.web.send(PageEvent::Loaded { tab, url, took }, cx);
    assert_ticked(&[TEST_PAGE, "a_loaded_page_is_heard"], &setup, cx);
}

#[gpui::test]
fn a_page_that_fails_is_heard(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let tab = press_open_test_page(&setup, cx);
    let url = "https://this-website-does-not-exist.invalid/".to_string();
    let problem = "no such website".to_string();
    setup
        .web
        .send(PageEvent::LoadFailed { tab, url, problem }, cx);
    assert_ticked(&[TEST_PAGE, "a_page_that_fails_is_heard"], &setup, cx);
}

/// WebKit shows that page, so tests/site_mods_in_webkit.rs checks it. Here, only that the test
/// page has a link that fails.
#[gpui::test]
fn a_page_that_cannot_load_shows_why(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    press_open_test_page(&setup, cx);
    let test_page = address_of_newest_tab(&setup);
    assert!(test_page.contains("this-website-does-not-exist.invalid"));
}

/// WebKit shows the warning, so tests/site_mods_in_webkit.rs checks that. Here, what the address
/// bar says about it.
#[gpui::test]
fn an_unsafe_certificate_is_shown(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    press_open_test_page(&setup, cx);
    assert_says_when_it_is_not_secure(&setup, cx);
}

/// WebKit shows that page, so tests/site_mods_in_webkit.rs checks it.
#[gpui::test]
fn an_empty_answer_is_explained(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    press_open_test_page(&setup, cx);
    let test_page = address_of_newest_tab(&setup);
    assert!(
        test_page.contains("httpbin.org%2Fstatus%2F500"),
        "{test_page}"
    );
}

#[gpui::test]
fn a_mod_opens_a_link_in_the_background(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let page = press_open_test_page(&setup, cx);
    let before = setup.web.open_tabs().len();
    press_link(&setup, page, "https://example.com/?background-link", cx);
    assert_eq!(setup.web.open_tabs().len(), before + 1);
    assert!(address_of_newest_tab(&setup).contains("Opened%20in%20the%20background"));
    assert_eq!(setup.find_shown_tab(cx), Some(page));
    let step = "a_mod_opens_a_link_in_the_background";
    assert_ticked(&[TEST_PAGE, step], &setup, cx);
}

/// The mods `glance` and `glance-card` draw the page of another tab with `TabPage`, and put
/// it in front.
#[gpui::test]
fn a_link_is_glanced_at(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let page = press_open_test_page(&setup, cx);
    let shift_click = |cx: &mut VisualTestContext| {
        let press = LinkPress {
            url: ORDINARY_LINK.into(),
            modifiers: Modifiers::shift(),
            mouse_button: Some(MouseButton::Left),
            wants_new_tab: false,
        };
        let before = setup.web.open_tabs().len();
        setup.web.press_link(page, press, cx);
        // At once, from the decision: the page loads while the card rises.
        assert_eq!(setup.web.open_tabs().len(), before + 1);
    };
    let glanced_tab = || {
        let glanced = newest_tab(&setup);
        assert_ne!(glanced, page);
        glanced
    };
    let find_card = |glanced: TabId, cx: &mut VisualTestContext| {
        let name = format!("page of tab {glanced}");
        cx.debug_bounds(Box::leak(name.into_boxed_str()))
    };
    let reloads = |tab: TabId| {
        setup
            .web
            .calls(tab)
            .iter()
            .filter(|call| *call == "reload")
            .count()
    };
    let wait = |milliseconds: u64, cx: &mut VisualTestContext| {
        cx.executor()
            .advance_clock(Duration::from_millis(milliseconds));
        cx.run_until_parked();
    };
    let pages = bounds_of("pages", cx);

    // The card rises empty, and draws the page when it is in place. Until then, keys are about
    // the page behind.
    shift_click(cx);
    let glanced = glanced_tab();
    wait(100, cx);
    assert!(
        find_card(glanced, cx).is_none(),
        "the page can't move with the card"
    );
    wait(300, cx);
    let card = find_card(glanced, cx).expect("the card should be over the page");
    // 90% as wide as the page area, and as high but for a margin, in the middle.
    let wide = card.size.width / pages.size.width;
    assert!((0.85..0.95).contains(&wide), "{pages:?} {card:?}");
    assert!(
        card.size.height > pages.size.height * 0.9,
        "{pages:?} {card:?}"
    );
    let off_centre = (card.center().x - pages.center().x).abs();
    assert!(off_centre < px(30.), "{pages:?} {card:?}");
    press_keys("cmd-r", cx);
    assert_eq!((reloads(glanced), reloads(page)), (1, 0));
    // Its tab closes at once, and the empty card shrinks.
    press_keys("escape", cx);
    assert!(!setup.web.is_open(glanced));
    assert!(find_card(glanced, cx).is_none());
    wait(300, cx);
    assert_eq!(setup.find_shown_tab(cx), Some(page));

    // The lower button, beside the card. The page grows with the card, and is then the tab.
    shift_click(cx);
    wait(400, cx);
    let glanced = glanced_tab();
    let card = find_card(glanced, cx).unwrap();
    click(card.top_right() + point(px(22.), px(48.)), cx);
    wait(120, cx);
    let growing = find_card(glanced, cx).expect("the page should grow with the card");
    assert!(growing.size.width > card.size.width, "{card:?} {growing:?}");
    wait(300, cx);
    assert!(find_card(glanced, cx).is_none());
    assert_eq!(setup.find_shown_tab(cx), Some(glanced));
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

/// A plain click on a link that the website made to open in a new tab is glanced at too. With
/// Cmd, it is not.
#[gpui::test]
fn a_link_for_a_new_tab_is_glanced_at(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let page = press_open_test_page(&setup, cx);
    let click = |modifiers: Modifiers, cx: &mut VisualTestContext| {
        let press = LinkPress {
            url: NEW_TAB_LINK.into(),
            modifiers,
            mouse_button: Some(MouseButton::Left),
            wants_new_tab: true,
        };
        setup.web.press_link(page, press, cx);
        cx.executor().advance_clock(Duration::from_millis(400));
        cx.run_until_parked();
    };
    let find_card = |cx: &mut VisualTestContext| {
        let name = format!("page of tab {}", newest_tab(&setup));
        cx.debug_bounds(Box::leak(name.into_boxed_str()))
    };
    let before = setup.web.open_tabs().len();
    click(Modifiers::default(), cx);
    assert!(find_card(cx).is_some(), "the card should be over the page");
    press_keys("escape", cx);
    assert_eq!(setup.web.open_tabs().len(), before);
    click(Modifiers::command(), cx);
    assert!(find_card(cx).is_none());
    assert_eq!(setup.find_shown_tab(cx), Some(page));
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

/// Shift-clicks a link in `tab`, and waits until the card is still.
fn shift_click_and_wait(setup: &Setup, tab: TabId, url: &str, cx: &mut VisualTestContext) {
    let press = LinkPress {
        url: url.into(),
        modifiers: Modifiers::shift(),
        mouse_button: Some(MouseButton::Left),
        wants_new_tab: false,
    };
    setup.web.press_link(tab, press, cx);
    cx.executor().advance_clock(Duration::from_millis(400));
    cx.run_until_parked();
}

/// A link in a glance opens in the same card, and never in a second glance.
#[gpui::test]
fn a_link_in_a_glance_opens_in_the_card(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let page = press_open_test_page(&setup, cx);
    shift_click_and_wait(&setup, page, ORDINARY_LINK, cx);
    let glanced = newest_tab(&setup);
    let tabs = setup.web.open_tabs();
    let link = "https://example.com/?in-the-glance";
    shift_click_and_wait(&setup, glanced, link, cx);
    assert_eq!(setup.web.open_tabs(), tabs);
    assert_eq!(
        setup.web.calls(glanced).last().unwrap(),
        &format!("follow {link}")
    );
    let name = format!("page of tab {glanced}");
    assert!(cx.debug_bounds(Box::leak(name.into_boxed_str())).is_some());
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

/// Cmd+L is about the glance while it is open, so a typed address opens in the card.
#[gpui::test]
fn an_address_is_typed_into_a_glance(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let page = press_open_test_page(&setup, cx);
    shift_click_and_wait(&setup, page, ORDINARY_LINK, cx);
    let glanced = newest_tab(&setup);
    let calls_of_page = setup.web.calls(page).len();
    press_keys("cmd-l", cx);
    cx.simulate_input("typed.example");
    press_keys("enter", cx);
    cx.run_until_parked();
    assert_eq!(
        setup.web.calls(glanced).last().unwrap(),
        "load https://typed.example"
    );
    assert_eq!(setup.web.calls(page).len(), calls_of_page);
    press_keys("escape", cx);
    cx.executor().advance_clock(Duration::from_millis(400));
    cx.run_until_parked();
    assert!(!setup.web.is_open(glanced));
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

/// Ctrl+Tab and Ctrl+Shift+Tab go to the tabs of the list, never to a glance's tab, which is
/// below the tab it came from.
#[gpui::test]
fn ctrl_tab_skips_a_glance(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let page = press_open_test_page(&setup, cx);
    press_open_two_tabs(cx);
    let tabs = setup.web.open_tabs();
    let [below_page, _] = tabs[tabs.len() - 2..] else {
        panic!("two tabs should have opened");
    };
    press_keys("ctrl-shift-tab", cx);
    press_keys("ctrl-shift-tab", cx);
    assert_eq!(setup.find_shown_tab(cx), Some(page));
    shift_click_and_wait(&setup, page, ORDINARY_LINK, cx);
    let glanced = newest_tab(&setup);
    assert_ne!(glanced, page);
    press_keys("ctrl-tab", cx);
    cx.executor().advance_clock(Duration::from_millis(400));
    cx.run_until_parked();
    assert!(!setup.web.is_open(glanced));
    assert_eq!(setup.find_shown_tab(cx), Some(below_page));
    press_keys("ctrl-shift-tab", cx);
    assert_eq!(setup.find_shown_tab(cx), Some(page));
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

#[gpui::test]
fn a_mod_blocks_a_link(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let page = press_open_test_page(&setup, cx);
    let before = setup.web.open_tabs();
    let link = "https://example.com/?blocked-link";
    press_link(&setup, page, link, cx);
    assert_eq!(setup.web.open_tabs(), before);
    assert_eq!(setup.web.calls(page)[1..], [format!("refuse {link}")]);
    assert_ticked(&[TEST_PAGE, "a_mod_blocks_a_link"], &setup, cx);
}

#[gpui::test]
fn a_mod_sends_a_link_elsewhere(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let page = press_open_test_page(&setup, cx);
    let before = setup.web.open_tabs();
    let link = "https://example.com/?redirected-link";
    press_link(&setup, page, link, cx);
    assert_eq!(setup.web.open_tabs(), before);
    let calls = setup.web.calls(page);
    assert_eq!(calls[1], format!("refuse {link}"));
    assert!(calls[2].starts_with("load data:") && calls[2].contains("Sent%20here%20by%20a%20mod"));
    assert_ticked(&[TEST_PAGE, "a_mod_sends_a_link_elsewhere"], &setup, cx);
}

#[gpui::test]
fn a_mod_chooses_the_next_tab(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    press_open_two_tabs(cx);
    let tabs = setup.web.open_tabs();
    let [chosen, closing] = tabs[tabs.len() - 2..] else {
        panic!("two tabs should have opened");
    };
    assert_eq!(setup.find_shown_tab(cx), Some(closing));
    press_keys("cmd-w", cx);
    cx.run_until_parked();
    assert!(!setup.web.is_open(closing));
    assert_eq!(setup.find_shown_tab(cx), Some(chosen));
    assert_ticked(&["a_mod_chooses_the_next_tab"], &setup, cx);
}

/// Where the buttons System, Light and Dark of `theme-toggle-panel` are, from its left.
const SYSTEM_BUTTON: f32 = 40.;
const LIGHT_BUTTON: f32 = 115.;
const DARK_BUTTON: f32 = 179.;

#[gpui::test]
fn switch_between_dark_and_light(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    // It would count from one again if it was started again.
    setup.write_mod("vertical-tabs", &test_mod("", "report(this.renders);"));
    wait_until_saves_are_noticed(cx);
    let times_drawn = |cx: &mut VisualTestContext| setup.click_and_get_report(cx).as_u64().unwrap();
    let mut drawn_before = times_drawn(cx);

    let seen = |cx: &mut VisualTestContext| {
        // Away from the buttons, so that the mouse doesn't colour them.
        cx.simulate_mouse_move(point(px(400.), px(400.)), None, Modifiers::default());
        cx.run_until_parked();
        [
            color_at("panel address-bar", 2., 2., cx),
            color_at("panel theme-toggle-panel", LIGHT_BUTTON, 24., cx),
            color_at("panel theme-toggle-panel", 300., 24., cx),
            color_at("panel vertical-tabs", 100., 300., cx),
        ]
    };
    let light = seen(cx);
    assert_eq!(light[0].to_rgb(), gpui::rgb(0xece9e4));
    assert_ne!(light[1], light[2], "the button can't be seen");
    let mut looks = Vec::new();
    // macOS is light in tests, so System after Light changes only which button is bright,
    // and a view that doesn't read the theme isn't run again.
    for (button, runs_every_view) in [
        (DARK_BUTTON, true),
        (LIGHT_BUTTON, true),
        (SYSTEM_BUTTON, false),
    ] {
        let button = bounds_of("panel theme-toggle-panel", cx).origin + point(px(button), px(24.));
        cx.simulate_mouse_move(button, None, Modifiers::default());
        click(button, cx);
        looks.push(seen(cx));
        let drawn_now = times_drawn(cx);
        assert_eq!(
            drawn_now > drawn_before,
            runs_every_view,
            "{drawn_now} {drawn_before}"
        );
        drawn_before = drawn_now;
    }
    for (dark, light) in looks[0].iter().zip(light) {
        assert!(dark.l < 0.35 && light.l > 0.7, "{dark:?} {light:?}");
    }
    assert_ne!(looks[1][1], light[1], "the chosen button isn't bright");
    assert_eq!(
        [looks[1][0], looks[1][2], looks[1][3]],
        [light[0], light[2], light[3]]
    );
    assert_eq!(looks[2], light);
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

#[gpui::test]
fn follow_macos_light_and_dark(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let is_window_dark = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        color_at("panel address-bar", 2., 2., cx).l < 0.35
    };
    assert!(!is_window_dark(cx) && !setup.web.is_dark.get());
    pretend_that_macos_shows(Appearance::Dark, cx);
    assert!(is_window_dark(cx) && setup.web.is_dark.get());
    pretend_that_macos_shows(Appearance::Light, cx);
    assert!(!is_window_dark(cx) && !setup.web.is_dark.get());

    // Light stays light, whatever macOS says.
    click_in("panel theme-toggle-panel", LIGHT_BUTTON, 24., cx);
    pretend_that_macos_shows(Appearance::Dark, cx);
    assert!(!is_window_dark(cx) && !setup.web.is_dark.get());
    // System shows what macOS shows now.
    click_in("panel theme-toggle-panel", SYSTEM_BUTTON, 24., cx);
    assert!(is_window_dark(cx) && setup.web.is_dark.get());
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

const GREEN_PANELS: &str = r##"{ "colors": {
    "background": "#ffffff", "foreground": "#000000", "primary": "#0000ff", "surface": "#00ff00"
} }"##;

fn color_of_panels(cx: &mut VisualTestContext) -> Rgba {
    color_at(TABS, 2., 300., cx).to_rgb()
}

#[gpui::test]
fn save_a_theme_of_your_own(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    click(bounds_of("panel address-bar", cx).center(), cx);
    cx.simulate_input("half");
    let standard = color_of_panels(cx);
    let theme = "setup/configs/checklist/themes/default-light.json";
    setup.folder.write(theme, GREEN_PANELS);
    wait_until_saves_are_noticed(cx);
    assert_eq!(color_of_panels(cx), gpui::rgb(0x00ff00));

    // A mistake changes nothing, until it is gone.
    setup.folder.write(theme, "{");
    wait_until_saves_are_noticed(cx);
    assert_eq!(color_of_panels(cx), gpui::rgb(0x00ff00));
    assert!(cx.debug_bounds("theme-problems").is_some());
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 1);
    assert!(text.contains(theme), "{text}");
    std::fs::remove_file(setup.folder.path().join(theme)).unwrap();
    wait_until_saves_are_noticed(cx);
    assert_eq!(color_of_panels(cx), standard);
    assert_eq!(setup.ask_for_problems(cx).1, 0);

    // What was typed is still there.
    cx.simulate_input("way");
    press_keys("enter", cx);
    wait_until_saves_are_noticed(cx);
    let tab = newest_tab(&setup);
    let last_call = setup.web.calls(tab).pop().unwrap();
    assert!(last_call.ends_with("?q=halfway"), "{last_call}");
}

#[gpui::test]
fn choose_themes_in_the_config(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let settings = "setup/configs/checklist/config.json";
    let chosen = r#"{ "name": "Checklist", "theme": { "light": "default-dark" } }"#;
    setup.folder.write(settings, chosen);
    wait_until_saves_are_noticed(cx);
    let dark = gpui::rgb(0x0c0d0f);
    assert_eq!(color_of_panels(cx), dark);

    setup
        .folder
        .write(settings, &chosen.replace("default-dark", "drak"));
    wait_until_saves_are_noticed(cx);
    assert_eq!(color_of_panels(cx), dark);
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 1);
    assert!(
        text.contains("no theme \"drak\". Available themes: default-dark, default-light"),
        "{text}"
    );
}

#[gpui::test]
fn copy_an_error_for_an_agent(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let settings = "setup/configs/checklist/config.json";
    let misspelled = r#"{ "name": "Checklist", "theme": { "light": "drak" } }"#;
    setup.folder.write(settings, misspelled);
    wait_until_saves_are_noticed(cx);
    let button = cx.debug_bounds("copy theme-problems for agent").unwrap();
    cx.simulate_click(button.center(), gpui::Modifiers::default());
    cx.run_until_parked();
    let copied = cx
        .read_from_clipboard()
        .and_then(|item| item.text())
        .unwrap();
    assert!(copied.contains("no theme \"drak\""), "{copied}");
    let setup_folder = setup.folder.path().join("setup");
    let says_where = format!(
        "My setup folder is {}. Read AGENTS.md",
        setup_folder.display()
    );
    assert!(copied.contains(&says_where), "{copied}");
    assert!(
        copied.contains("Config in use: Checklist (configs/checklist)"),
        "{copied}"
    );
}

#[gpui::test]
fn the_config_in_use_is_named(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 0, "{text}");
    let expected =
        "Config in use: Checklist (configs/checklist). `check` looks only at this config.";
    assert!(text.starts_with(expected), "{text}");
}

const OTHER_CONFIG: &str = r#"{ "config": "checklist-other" }"#;
/// Each item of Mods → Load Config, with whether it has a tick. A line is "-".
fn read_configs_in_menu(cx: &mut VisualTestContext) -> Vec<(String, bool)> {
    let items = find_menu("Load Config", cx).unwrap().items.into_iter();
    let describe = |item| match item {
        OwnedMenuItem::Action { name, checked, .. } => (name, checked),
        _ => ("-".into(), false),
    };
    items.map(describe).collect()
}

#[gpui::test]
fn the_menu_lists_every_config(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let expected = |yours: &[(&str, bool)]| -> Vec<(String, bool)> {
        let items = yours.iter().copied();
        items.map(|(title, tick)| (title.into(), tick)).collect()
    };
    let both = [("Checklist", true), ("Checklist Other", false)];
    assert_eq!(read_configs_in_menu(cx), expected(&both));

    // A copy that has no name of its own yet.
    setup.folder.write(
        "setup/configs/copy/config.json",
        r#"{ "name": "Checklist" }"#,
    );
    wait_until_saves_are_noticed(cx);
    let with_copy = [
        ("Checklist (checklist)", true),
        ("Checklist Other", false),
        ("Checklist (copy)", false),
    ];
    assert_eq!(read_configs_in_menu(cx), expected(&with_copy));
    fs::remove_dir_all(setup.folder.path().join("setup/configs/copy")).unwrap();
    wait_until_saves_are_noticed(cx);
    assert_eq!(read_configs_in_menu(cx), expected(&both));
}

#[gpui::test]
fn a_mistake_in_the_settings_stops_the_menu(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    setup.folder.write("setup/settings.json", "{ oops");
    choose_menu_item("Load Config", "Checklist Other", cx);
    let (title, message) = cx.pending_prompt().unwrap();
    assert_eq!(title, "Could not load this config");
    assert!(message.contains("settings.json: key must be"), "{message}");
    press_in_dialog("OK", cx);
    assert_eq!(setup.folder.read("setup/settings.json"), "{ oops");
    assert!(setup.restarts.borrow().is_empty());
}

#[gpui::test]
fn choosing_another_config_offers_a_restart(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let checklist = setup.folder.read("setup/settings.json");
    setup.folder.write("setup/settings.json", OTHER_CONFIG);
    wait_until_saves_are_noticed(cx);
    let (notice, pages) = (bounds_of("notice", cx), bounds_of("pages", cx));
    assert_eq!(
        (notice.left(), notice.right()),
        (pages.left(), pages.right())
    );
    assert_eq!(notice.bottom(), pages.top());
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 0, "{text}");
    let notice = "Config switch detected: looks like you switched to Checklist Other. To use it, \
                  choose Mods → Restart Browser.";
    assert!(text.contains(notice), "{text}");
    // Only after the restart.
    assert!(
        text.starts_with("Config in use: Checklist (configs/checklist)"),
        "{text}"
    );
    assert!(cx.debug_bounds(CHECKLIST).is_some());

    choose_menu_item("Mods", "Restart Browser", cx);
    assert_eq!(*setup.restarts.borrow(), [false]);

    setup.folder.write("setup/settings.json", &checklist);
    wait_until_saves_are_noticed(cx);
    assert!(cx.debug_bounds("notice").is_none());
    assert!(!setup.ask_for_problems(cx).0.contains(notice));
}

#[gpui::test]
fn restart_into_another_config(cx: &mut TestAppContext) {
    let mut first = cx.new_app();
    let (setup, window) = open_test_config(&mut first);
    open_new_tabs(2, window);
    wait_until_saves_are_noticed(window);
    let tabs = setup.web.open_tabs().len();
    // The one in use needs no restart.
    choose_menu_item("Load Config", "Checklist", window);
    assert!(setup.restarts.borrow().is_empty());
    choose_menu_item("Load Config", "Checklist Other", window);
    assert_eq!(*setup.restarts.borrow(), [false]);
    // What the new process does.
    let (setup, cx) = open_again(setup, cx);
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 0, "{text}");
    assert!(
        text.starts_with("Config in use: Checklist Other (configs/checklist-other)"),
        "{text}"
    );
    assert!(cx.debug_bounds(CHECKLIST).is_none());
    let tabs_panel = bounds_of("panel vertical-tabs", cx);
    assert!(bounds_of("pages", cx).right() <= tabs_panel.left());
    assert!(cx.debug_bounds("notice").is_none());
    assert!(read_configs_in_menu(cx).contains(&("Checklist Other".into(), true)));
    // Only the one on screen has loaded, so a mod counts them.
    let counter = test_mod("", "report(core.getOpenTabs().length);");
    setup.write_mod("vertical-tabs", &counter);
    wait_until_saves_are_noticed(cx);
    click(bounds_of("panel vertical-tabs", cx).center(), cx);
    let report = format!("load data:,{tabs}");
    let tabs_now = setup.web.open_tabs().into_iter();
    let mut calls = tabs_now.flat_map(|tab| setup.web.calls(tab));
    assert!(calls.any(|call| call == report), "{report}");
}

#[gpui::test]
fn make_a_new_config_from_a_template(cx: &mut TestAppContext) {
    const MENU: &str = "New Config from Template";
    const ITEM: &str = "Horizontal tabs…";
    const CONFIG: &str = "setup/configs/my-config/config.json";
    let mut first = cx.new_app();
    let (setup, window) = open_test_config(&mut first);
    let settings = setup.folder.read("setup/settings.json");
    let is_there = |setup: &Setup| setup.folder.path().join(CONFIG).exists();
    // Also the templates that a new user isn't offered.
    let templates = find_menu(MENU, window).unwrap().items.into_iter();
    let templates: Vec<_> = templates
        .map(|item| match item {
            OwnedMenuItem::Action { name, .. } => name,
            _ => "-".into(),
        })
        .collect();
    assert_eq!(
        templates,
        ["Vertical tabs…", "Horizontal tabs…", "Windows 98…"]
    );
    choose_menu_item(MENU, ITEM, window);
    let (title, message) = window.pending_prompt().unwrap();
    assert_eq!(title, "Create a new config from Horizontal tabs?");
    assert!(message.starts_with("Traditional, "), "{message}");
    assert!(message.contains("The browser restarts"), "{message}");
    press_in_dialog("Cancel", window);
    assert!(!is_there(&setup) && setup.restarts.borrow().is_empty());

    // Nothing is made before every question has an answer.
    send_file(&setup, "a.txt", window);
    let file = setup.folder.path().join("home/Downloads/a.txt");
    save_as(Some(&file), &setup, window);
    choose_menu_item(MENU, ITEM, window);
    press_in_dialog("Create", window);
    let title = "Restart to load the new config?";
    assert_dialog(title, "1 download will stop.", window);
    press_in_dialog("Cancel", window);
    assert!(!is_there(&setup) && setup.restarts.borrow().is_empty());
    assert_eq!(setup.folder.read("setup/settings.json"), settings);

    // Nor with a mistake in the settings.
    setup.folder.write("setup/settings.json", "{ oops");
    choose_menu_item(MENU, ITEM, window);
    press_in_dialog("Create", window);
    press_in_dialog("Restart", window);
    assert_eq!(
        window.pending_prompt().unwrap().0,
        "Could not create a config"
    );
    press_in_dialog("OK", window);
    assert!(!is_there(&setup) && setup.restarts.borrow().is_empty());

    setup.folder.write("setup/settings.json", &settings);
    choose_menu_item(MENU, ITEM, window);
    press_in_dialog("Create", window);
    press_in_dialog("Restart", window);
    assert_eq!(*setup.restarts.borrow(), [false]);
    // What the new process does.
    let (setup, cx) = open_again(setup, cx);
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 0, "{text}");
    let expected = "Config in use: My config (configs/my-config)";
    assert!(text.starts_with(expected), "{text}");
    assert!(cx.debug_bounds("panel horizontal-tabs").is_some());
    assert!(read_configs_in_menu(cx).contains(&("My config".into(), true)));
}

/// In vertical-tabs, the window is empty behind the search box, also at the start.
#[gpui::test]
fn the_search_box_follows_the_last_tab(cx: &mut TestAppContext) {
    let (setup, cx) = open_vertical_tabs_without_tabs(cx);
    assert!(cx.debug_bounds(SEARCH_BOX).is_some());
    assert!(setup.web.open_tabs().is_empty());
    open_first_tab_from_search_box(cx);
    assert!(!is_floating_panel_open(cx));
    let tab = setup.web.open_tabs()[0];
    assert_eq!(setup.web.open_tabs(), [tab]);
    assert_eq!(
        setup.web.calls(tab).last().unwrap(),
        "load https://start.example"
    );
    // After the last tab, Escape leaves the window empty.
    press_keys("cmd-w", cx);
    assert!(setup.web.open_tabs().is_empty());
    assert!(cx.debug_bounds(SEARCH_BOX).is_some());
    press_keys("escape", cx);
    assert!(!is_floating_panel_open(cx));
    assert!(setup.web.open_tabs().is_empty());
    // The menu item “New Tab” asks what to open too.
    choose_menu_item("Tabs", "New Tab", cx);
    assert!(cx.debug_bounds(SEARCH_BOX).is_some());
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

#[gpui::test]
fn restart_in_safe_mode(cx: &mut TestAppContext) {
    let mut first = cx.new_app();
    let (setup, window) = open_test_config(&mut first);
    setup.folder.write(
        "setup/configs/checklist/mods/vertical-tabs/main.js",
        "broken(",
    );
    choose_menu_item("Mods", "Restart in Safe Mode", window);
    assert_eq!(*setup.restarts.borrow(), [true]);
    // What the new process does.
    setup.folder.write(IGNORE_YOUR_FILES, "");
    let (setup, cx) = open_again(setup, cx);
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 0, "{text}");
    assert!(
        text.contains("Safe Mode: the browser runs a template"),
        "{text}"
    );
    assert!(cx.debug_bounds("panel horizontal-tabs").is_some());
    assert!(cx.debug_bounds(CHECKLIST).is_none());
    choose_menu_item("Mods", "Restart With Your Config", cx);
    assert_eq!(*setup.restarts.borrow(), [false]);
}

#[gpui::test]
fn a_restart_asks_about_downloads(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    send_file(&setup, "a.txt", cx);
    let file = setup.folder.path().join("home/Downloads/a.txt");
    save_as(Some(&file), &setup, cx);
    let settings = setup.folder.read("setup/settings.json");
    choose_menu_item("Load Config", "Checklist Other", cx);
    assert_dialog(
        "Restart to load Checklist Other?",
        "1 download will stop.",
        cx,
    );
    press_in_dialog("Cancel", cx);
    assert!(!cx.has_pending_prompt());
    assert!(setup.restarts.borrow().is_empty());
    assert_eq!(setup.folder.read("setup/settings.json"), settings);
    assert!(cx.debug_bounds(CHECKLIST).is_some());
    choose_menu_item("Load Config", "Checklist Other", cx);
    press_in_dialog("Restart", cx);
    assert_eq!(*setup.restarts.borrow(), [false]);
    let settings = setup.folder.read("setup/settings.json");
    assert!(settings.contains("checklist-other"), "{settings}");

    choose_menu_item("Mods", "Restart Browser", cx);
    assert_dialog("Restart the browser?", "1 download will stop.", cx);
    press_in_dialog("Cancel", cx);
    assert_eq!(setup.restarts.borrow().len(), 1);
}

#[gpui::test]
fn a_missing_config_is_not_offered(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    setup
        .folder
        .write("setup/settings.json", r#"{ "config": "nowhere" }"#);
    wait_until_saves_are_noticed(cx);
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 1, "{text}");
    assert!(
        text.contains("there is no configs/nowhere. There are: checklist, checklist-other"),
        "{text}"
    );
    let menu = read_configs_in_menu(cx);
    assert!(menu.iter().all(|(title, _)| title != "nowhere"), "{menu:?}");
    assert!(cx.debug_bounds("notice").is_none());
}

#[gpui::test]
fn files_at_the_top_are_explained(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    setup.folder.write("setup/mods/x/mod.json", "{}");
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 0, "{text}");
    for expected in [
        "setup/mods: the browser no longer reads this at the top of the setup folder",
        "Move it into configs/checklist/mods",
    ] {
        assert!(text.contains(expected), "{text}");
    }
}

#[gpui::test]
fn edits_to_a_template_are_explained(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let file = "setup/reference/templates/vertical-tabs/layout.json";
    let layout = setup.folder.read(file);
    setup.folder.write(file, &format!("{layout} "));
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 0, "{text}");
    for expected in [
        "vertical-tabs/layout.json: an edit in reference/ never runs",
        "Edit configs/checklist instead",
    ] {
        assert!(text.contains(expected), "{text}");
    }
}

#[gpui::test]
fn an_agent_finds_the_example_mods(cx: &mut TestAppContext) {
    let (setup, _) = open_test_config(cx);
    let example = "reference/example-mods/spotify-controls/";
    assert!(setup.folder.read("setup/AGENTS.md").contains(example));
    let readme = setup.folder.read(&format!("setup/{example}README.md"));
    assert!(readme.contains("Client ID"));
}

#[gpui::test]
fn a_config_links_to_a_mod_of_the_app(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let mods = setup.folder.path().join("setup/configs/checklist/mods");
    assert!(!mods.join("find-in-page/main.js").exists());
    press_keys("cmd-f", cx);
    assert!(cx.debug_bounds("panel floating find-in-page").is_some());
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 0, "{text}");
    let in_the_app = setup.folder.path().join("app/mods/find-in-page");
    let expected = format!("\"floating find-in-page\"): {}", in_the_app.display());
    assert!(text.contains(&expected), "{text}");

    // Without its folder it doesn't run, though the app still has it.
    fs::rename(mods.join("find-in-page"), setup.folder.path().join("away")).unwrap();
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 1, "{text}");
    let expected = "cp -R reference/app-mod-links/find-in-page configs/checklist/mods/find-in-page";
    assert!(text.contains(expected), "{text}");
    // Nobody wrote cmd-f in this config, so that isn't a mistake.
    assert!(!text.contains("cmd-f"), "{text}");

    // What the message says puts it back.
    let link = setup.folder.path().join("setup/reference/app-mod-links");
    fs::rename(link.join("find-in-page"), mods.join("find-in-page")).unwrap();
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 0, "{text}");
}

#[gpui::test]
fn a_missing_config_is_explained(cx: &mut TestAppContext) {
    let (setup, _) = open_test_config(&mut cx.new_app());
    setup
        .folder
        .write("setup/settings.json", r#"{ "config": "nowhere" }"#);
    let (setup, cx) = open_again(setup, cx);
    assert!(cx.debug_bounds(CHECKLIST).is_none());
    assert!(cx.debug_bounds("panel horizontal-tabs").is_some());
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 1, "{text}");
    assert!(
        text.starts_with(
            "Config in use: Horizontal tabs (the template horizontal-tabs, from the app)"
        ),
        "{text}"
    );
    let expected = "there is no configs/nowhere. There are: checklist, checklist-other";
    assert!(text.contains(expected), "{text}");
}

/// There is nothing to keep then, and the browser must open.
#[gpui::test]
fn a_broken_theme_at_the_start_is_replaced(cx: &mut TestAppContext) {
    let folder = TemporaryFolder::new();
    folder.write("setup/configs/test/themes/default-light.json", "{");
    let (setup, cx) = open_in(folder, cx);
    assert_eq!(color_of_panels(cx), gpui::rgb(0xece9e4));
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 1);
    assert!(
        text.contains("Using default-light and default-dark until this is fixed."),
        "{text}"
    );
}

/// Opens a tab for this page in the list, and says that the page is loading.
fn open_page(setup: &Setup, url: &str, cx: &mut VisualTestContext) -> TabId {
    open_new_tabs(1, cx);
    let tab = newest_tab(setup);
    setup.web.set_url(tab, url, cx);
    tell_about_icon(
        setup,
        PageIconEvent::Loads {
            tab,
            url: url.into(),
        },
        cx,
    );
    tab
}

fn tell_about_icon(setup: &Setup, event: PageIconEvent, cx: &mut VisualTestContext) {
    setup.web.icons.tell(event);
    cx.run_until_parked();
}

fn name_icon(setup: &Setup, tab: TabId, url: &str, icon: &str, cx: &mut VisualTestContext) {
    setup.web.icons.name_icon(tab, url, icon);
    cx.run_until_parked();
}

fn answer_with_icon(setup: &Setup, icon: &str, cx: &mut VisualTestContext) {
    let file = make_icon_file([255, 0, 0]);
    assert!(setup.web.icons.answer(icon, Ok(file)));
    cx.run_until_parked();
}

/// WebKit sends the user agent, so tests/site_mods_in_webkit.rs checks what a website gets.
/// Here, only that google.com opens in a tab of the list.
#[gpui::test]
fn google_looks_as_it_does_in_safari(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    open_page(&setup, "https://www.google.com/", cx);
    let in_list = bounds_of("gray box of https://www.google.com/", cx);
    assert!(bounds_of(TABS, cx).contains(&in_list.center()));
}

#[gpui::test]
fn tabs_show_the_icon_of_their_website(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let url = "https://github.com/";
    let icon = "https://github.githubassets.com/favicon.png";
    let tab = open_page(&setup, url, cx);
    let gray_box = bounds_of("gray box of https://github.com/", cx);
    assert_eq!(gray_box.size, size(px(16.), px(16.)));
    assert!(bounds_of(TABS, cx).contains(&gray_box.center()));
    name_icon(&setup, tab, url, icon, cx);
    tell_about_icon(&setup, PageIconEvent::StoppedLoading(tab), cx);
    assert!(cx.debug_bounds("gray box of https://github.com/").is_some());
    answer_with_icon(&setup, icon, cx);
    // Nothing moves.
    assert_eq!(bounds_of("icon of https://github.com/", cx), gray_box);
    assert!(cx.debug_bounds("gray box of https://github.com/").is_none());

    // One without an icon.
    let tab = open_page(&setup, "data:text/html,plain", cx);
    assert!(
        cx.debug_bounds("gray box of data:text/html,plain")
            .is_some()
    );
    tell_about_icon(&setup, PageIconEvent::StoppedLoading(tab), cx);
    assert!(cx.debug_bounds("letter of data:text/html,plain").is_some());

    // In a pinned tile it is as large, but somewhere else.
    let pin = 2;
    choose_in_menu(pin, 60., middle_of_row(1) + 18., cx);
    let in_tile = bounds_of("icon of https://github.com/", cx);
    assert_eq!(in_tile.size, gray_box.size);
    assert_ne!(in_tile.origin, gray_box.origin);
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 0, "{text}");
}

#[gpui::test]
fn two_pages_of_one_website_keep_their_own_icons(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let (home, home_icon) = ("https://www.google.com/", "https://www.google.com/g.ico");
    let (maps, maps_icon) = (
        "https://www.google.com/maps",
        "https://www.google.com/pin.ico",
    );
    for (url, icon) in [(home, home_icon), (maps, maps_icon)] {
        let tab = open_page(&setup, url, cx);
        name_icon(&setup, tab, url, icon, cx);
    }
    // Only one of them is there yet.
    answer_with_icon(&setup, maps_icon, cx);
    assert!(
        cx.debug_bounds("icon of https://www.google.com/maps")
            .is_some()
    );
    assert!(
        cx.debug_bounds("gray box of https://www.google.com/")
            .is_some()
    );
    answer_with_icon(&setup, home_icon, cx);
    assert!(cx.debug_bounds("icon of https://www.google.com/").is_some());
    assert_eq!(setup.web.icons.take_asked(), [home_icon, maps_icon]);
}

#[gpui::test]
fn an_icon_fits_the_light_or_dark_theme(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let url = "https://github.com/";
    let tab = open_page(&setup, url, cx);
    name_icon(&setup, tab, url, "https://github.com/black.png", cx);
    let black = make_icon_file([0, 0, 0]);
    let icons = setup.web.icons.clone();
    assert!(icons.answer("https://github.com/black.png", Ok(black)));
    cx.run_until_parked();
    // What a `SiteIcon` draws, which asks the same.
    let seen = |cx: &mut VisualTestContext| {
        assert!(cx.debug_bounds("icon of https://github.com/").is_some());
        cx.update(|_, cx| match look_up_icon(url, cx.theme().is_dark(), cx) {
            SiteIconNow::Known(picture) => picture.as_bytes(0).unwrap()[0],
            _ => panic!("it has no icon"),
        })
    };
    assert!(!setup.web.is_dark.get());
    assert_eq!(seen(cx), 0);

    // Websites are told, and then this one names another icon.
    click_in("panel theme-toggle-panel", DARK_BUTTON, 24., cx);
    assert!(setup.web.is_dark.get());
    wait_until_saves_are_noticed(cx);
    icons.name_icon_in_mode(true, tab, url, "https://github.com/white.png");
    cx.run_until_parked();
    let white = make_icon_file([255, 255, 255]);
    assert!(icons.answer("https://github.com/white.png", Ok(white)));
    cx.run_until_parked();
    assert_eq!(seen(cx), 255);

    // Back at once, before the page has said anything.
    click_in("panel theme-toggle-panel", SYSTEM_BUTTON, 24., cx);
    assert!(!setup.web.is_dark.get());
    assert_eq!(seen(cx), 0);
}

#[gpui::test]
fn icons_are_still_there_after_a_restart(cx: &mut TestAppContext) {
    let mut first = cx.new_app();
    let (setup, window) = open_test_config(&mut first);
    // Where the fake web engine says that every page is when it has loaded again.
    for url in ["https://other.example/", "https://example.com/"] {
        let icon = format!("{url}icon.png");
        let tab = open_page(&setup, url, window);
        name_icon(&setup, tab, url, &icon, window);
        answer_with_icon(&setup, &icon, window);
    }
    wait_until_saves_are_noticed(window);
    wait_until_saves_are_noticed(window);

    let (setup, cx) = open_again(setup, cx);
    // Only the page on screen has loaded.
    assert_eq!(setup.web.open_tabs().len(), 1);
    for icon in [
        "icon of https://other.example/",
        "icon of https://example.com/",
    ] {
        assert!(cx.debug_bounds(icon).is_some(), "{icon}");
    }
    assert!(setup.web.icons.take_asked().is_empty());
}

const TABS: &str = "panel vertical-tabs";
/// The middle of the buttons at the end of a row, and at the right of the bottom bar.
const LAST_BUTTON: f32 = 212.;

/// The tabs and folders in the list, from the top. A tab is named by its place in
/// `tabs`, with `*` if it is a favorite and `/` if it is in a folder.
fn read_list(tabs: &[TabId], setup: &Setup, cx: &mut VisualTestContext) -> Vec<String> {
    let items = read_from("tab-organizer", "items", setup, cx);
    let describe = |item: &Value| {
        let place = tabs.iter().position(|tab| item["id"] == tab.to_string());
        match place {
            None => item["name"].as_str().unwrap().to_string(),
            Some(place) if item["section"] == "favorites" => format!("*{place}"),
            Some(place) if item["folder"].is_null() => place.to_string(),
            Some(place) => format!("/{place}"),
        }
    };
    items.as_array().unwrap().iter().map(describe).collect()
}

/// The middle of the buttons below the list.
fn middle_of_bottom_bar(cx: &mut VisualTestContext) -> f32 {
    f32::from(bounds_of(TABS, cx).size.height) - 28.
}

#[gpui::test]
fn open_a_tab_from_the_list(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    click_in(TABS, 60., 62., cx);
    wait_until_saves_are_noticed(cx);
    assert_eq!(setup.web.open_tabs().len(), 2);
    assert_eq!(setup.find_shown_tab(cx), Some(newest_tab(&setup)));
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

#[gpui::test]
fn close_a_tab_in_the_list(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    open_new_tabs(1, cx);
    let shown = setup.find_shown_tab(cx).unwrap();
    click_in(TABS, LAST_BUTTON, middle_of_row(0), cx);
    assert_eq!(setup.web.open_tabs(), [shown]);
    assert_eq!(setup.find_shown_tab(cx), Some(shown));
}

#[gpui::test]
fn pin_tabs_as_tiles(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    open_new_tabs(2, cx);
    let tabs = setup.web.open_tabs();
    let pin = 2;
    choose_in_menu(pin, 60., middle_of_row(0) + 18., cx);
    let height_of_tiles = 73.;
    choose_in_menu(pin, 60., height_of_tiles + middle_of_row(0) + 18., cx);
    let in_tile = |x| point(px(x), px(68.));
    // Onto the right half of the second.
    drag_to(in_tile(34.), in_tile(105.), cx);
    click(in_tile(34.), cx);
    assert_eq!(setup.find_shown_tab(cx), Some(tabs[1]));
    assert_eq!(read_list(&tabs, &setup, cx), ["*1", "*0", "2"]);
}

/// What `tab-organizer` lists. Reading it takes the place of the list of tabs, so that is put back.
fn read_tabs_and_put_back_list(setup: &Setup, cx: &mut VisualTestContext) -> Value {
    let items = read_from("tab-organizer", "items", setup, cx);
    let repository = Path::new(env!("CARGO_MANIFEST_DIR"));
    let list = repository.join("test-config/configs/checklist/mods/vertical-tabs/main.js");
    setup.write_mod("vertical-tabs", &fs::read_to_string(list).unwrap());
    wait_until_saves_are_noticed(cx);
    items
}

/// Where a site icon of `url` is drawn, whether its picture is known yet or not.
pub(super) fn find_site_icon(url: &str, cx: &mut VisualTestContext) -> Option<Bounds<Pixels>> {
    ["icon of", "gray box of", "letter of"]
        .into_iter()
        .find_map(|kind| {
            let name: &'static str = Box::leak(format!("{kind} {url}").into_boxed_str());
            cx.debug_bounds(name)
        })
}

#[gpui::test]
fn keep_a_pinned_tab_and_its_page(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let (pinned_page, other_page) = ("https://example.com/", "https://example.com/more");
    let tab = open_page(&setup, pinned_page, cx);
    // After Reload, Duplicate, Pin or Unpin, Close, and Close the others.
    let last_choice = 5;
    choose_in_menu(last_choice, 60., middle_of_row(1) + 18., cx);
    let items = read_tabs_and_put_back_list(&setup, cx);
    assert_eq!(items[0]["section"], "pinned", "{items}");
    assert_eq!(items[0]["pinnedPage"]["url"], pinned_page, "{items}");

    // It left its page: "icon / title", with the icon of the page it is on, where the icon of
    // every row is. A click on it goes back.
    let first_icon = find_site_icon(pinned_page, cx).unwrap();
    setup.web.set_url(tab, other_page, cx);
    let before_slash = find_site_icon(other_page, cx).expect("the icon of the page it is on");
    assert_eq!(before_slash.origin.x, first_icon.origin.x);
    click(before_slash.center(), cx);
    wait_until_saves_are_noticed(cx);
    let load = format!("load {pinned_page}");
    assert_eq!(setup.web.calls(tab).last(), Some(&load));
    setup.web.set_url(tab, pinned_page, cx);
    assert!(find_site_icon(other_page, cx).is_none());
    assert_eq!(setup.find_shown_tab(cx), Some(tab));

    // The page it is on becomes its pinned page.
    setup.web.set_url(tab, other_page, cx);
    choose_in_menu(last_choice, 60., middle_of_row(0) + 18., cx);
    let items = read_tabs_and_put_back_list(&setup, cx);
    assert_eq!(items[0]["pinnedPage"]["url"], other_page, "{items}");
    assert_eq!(
        find_site_icon(other_page, cx).unwrap().origin.x,
        first_icon.origin.x
    );

    // − closes the tab, and the row stays. Clicking it opens its pinned page again.
    click_in(TABS, LAST_BUTTON, middle_of_row(0), cx);
    wait_until_saves_are_noticed(cx);
    assert!(!setup.web.open_tabs().contains(&tab));
    let items = read_tabs_and_put_back_list(&setup, cx);
    assert_eq!(items[0]["isOpen"], false, "{items}");
    click_in(TABS, 60., middle_of_row(0), cx);
    wait_until_saves_are_noticed(cx);
    let reopened = newest_tab(&setup);
    assert_ne!(reopened, tab);
    assert_eq!(setup.web.calls(reopened)[0], format!("load {other_page}"));
    let items = read_tabs_and_put_back_list(&setup, cx);
    assert_eq!(items[0]["id"], reopened.to_string(), "{items}");
    assert_eq!(items[0]["isOpen"], true, "{items}");
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

#[gpui::test]
fn put_a_tab_in_a_folder(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    open_new_tabs(1, cx);
    let tabs = setup.web.open_tabs();
    let bottom_bar = middle_of_bottom_bar(cx);
    click_in(TABS, 28., bottom_bar, cx);
    wait_until_saves_are_noticed(cx);
    click_in(TABS, 100., middle_of_row(0), cx);
    press_keys("cmd-a", cx);
    cx.simulate_input("Work");
    press_keys("enter", cx);
    let (folder, first_tab) = (middle_of_row(0), middle_of_row(1));
    drag_to(
        point(px(60.), px(first_tab)),
        point(px(60.), px(folder)),
        cx,
    );
    // Hidden, so the second tab is there now.
    click_in(TABS, 60., folder, cx);
    click_in(TABS, 60., middle_of_row(1), cx);
    assert_eq!(setup.find_shown_tab(cx), Some(tabs[1]));
    assert_eq!(read_list(&tabs, &setup, cx), ["Work", "/0", "1"]);
}

#[gpui::test]
fn rename_tabs_and_folders(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let (page, other_page) = ("https://example.com/", "https://example.com/more");
    let tab = open_page(&setup, page, cx);
    let is_typing =
        |cx: &mut VisualTestContext| cx.update(|window, _| is_text_field_focused(window));
    let name_of = |id: String, items: &Value| {
        let items = items.as_array().unwrap();
        items.iter().find(|item| item["id"] == id).unwrap()["name"].clone()
    };
    let row = point(px(100.), px(middle_of_row(1)));
    double_click(row, cx);
    assert!(is_typing(cx));
    assert_nothing_is_dragged_after_click(page, row, cx);
    press_keys("cmd-a", cx);
    cx.simulate_input("Mine");
    press_keys("enter", cx);
    wait_until_saves_are_noticed(cx);
    assert!(!is_typing(cx));
    assert_nothing_is_dragged_after_click(page, row, cx);

    // The name stays after a link. Escape keeps it.
    let move_to_pinned = 5;
    choose_in_menu(move_to_pinned, 60., middle_of_row(1) + 18., cx);
    setup.web.set_url(tab, other_page, cx);
    // After Reload, Duplicate, Pin, Close, Close the others and Replace Pinned URL with Current.
    let rename = 6;
    choose_in_menu(rename, 60., middle_of_row(0) + 18., cx);
    assert!(is_typing(cx));
    cx.simulate_input("Not this");
    press_keys("escape", cx);
    assert!(!is_typing(cx));

    // A folder, which goes first among the normal ones.
    click_in(TABS, 28., middle_of_bottom_bar(cx), cx);
    wait_until_saves_are_noticed(cx);
    press_keys("enter", cx);
    wait_until_saves_are_noticed(cx);
    double_click(point(px(100.), px(middle_of_row(1))), cx);
    assert!(is_typing(cx));
    press_keys("cmd-a", cx);
    cx.simulate_input("Work");
    click(bounds_of("pages", cx).center(), cx);
    wait_until_saves_are_noticed(cx);
    assert!(!is_typing(cx));
    let items = read_tabs_and_put_back_list(&setup, cx);
    assert_eq!(name_of(tab.to_string(), &items), "Mine", "{items}");
    assert_eq!(items[1]["name"], "Work", "{items}");

    // Without a name, it has the title of its page again.
    double_click(point(px(100.), px(middle_of_row(0))), cx);
    press_keys("cmd-a backspace enter", cx);
    wait_until_saves_are_noticed(cx);
    let items = read_tabs_and_put_back_list(&setup, cx);
    assert!(name_of(tab.to_string(), &items).is_null(), "{items}");
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

#[gpui::test]
fn reopen_a_closed_tab(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    open_new_tabs(1, cx);
    press_keys("cmd-w", cx);
    wait_until_saves_are_noticed(cx);
    assert_eq!(setup.web.open_tabs().len(), 1);
    let bottom_bar = middle_of_bottom_bar(cx);
    click_in(TABS, LAST_BUTTON, bottom_bar, cx);
    wait_until_saves_are_noticed(cx);
    assert_eq!(setup.web.open_tabs().len(), 2);
}

/// What the mod does in a page is tested in tests/site_mods_in_webkit.rs, with a real one.
#[gpui::test]
fn a_site_mod_hides_and_shows_text(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 0, "{text}");
    assert!(text.contains("hide-text (site mod): "), "{text}");
    // Many extensions from other people ask for more than they need.
    assert!(
        text.contains("the permission \"fontSettings\" isn't there yet"),
        "{text}"
    );
    let running = setup.web.site_mods.running.borrow();
    let site_mod = &running["hide-text"];
    assert_eq!(site_mod.sites, ["https://example.com/*"]);
    assert!(site_mod.permissions.is_empty());
}

/// That it does block is also tested in tests/site_mods_in_webkit.rs.
#[gpui::test]
fn a_site_mod_blocks_an_ad(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    press_open_test_page(&setup, cx);
    assert!(address_of_newest_tab(&setup).contains("example.com%2F%3Fpretend-ad"));
    assert_eq!(setup.ask_for_problems(cx).1, 0);
    let find_blocker = || {
        let running = setup.web.site_mods.running.borrow();
        running.get("pretend-ad-blocker").cloned()
    };
    let blocker = find_blocker().unwrap();
    assert_eq!(blocker.permissions, ["declarativeNetRequest"]);
    let folder = setup
        .folder
        .path()
        .join("setup/configs/checklist/mods/pretend-ad-blocker");
    fs::remove_dir_all(folder).unwrap();
    assert_eq!(setup.ask_for_problems(cx).1, 0);
    assert!(find_blocker().is_none());
}

/// The test config with the ad blocker that ships in place of its link. Needs the internet the
/// first time.
fn open_test_config_with_the_shipped_ad_blocker(
    cx: &mut TestAppContext,
) -> (Setup, &mut VisualTestContext) {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("get-ublock-origin-lite.sh");
    let output = Command::new(script).output().unwrap();
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{errors}");
    let ad_blocker = String::from_utf8(output.stdout).unwrap();

    let (setup, cx) = open_test_config(cx);
    let link = setup.folder.path().join(SHIPPED_AD_BLOCKER);
    fs::remove_dir_all(&link).unwrap();
    let mut copy = Command::new("cp");
    copy.args(["-R", ad_blocker.trim()]).arg(&link);
    assert!(copy.status().unwrap().success());
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 0, "{text}");
    (setup, cx)
}

const SHIPPED_AD_BLOCKER: &str = "setup/configs/checklist/mods/ublock-origin-lite";

/// That the shipped one does block is tested in tests/site_mods_in_webkit.rs.
#[gpui::test]
fn the_browser_comes_with_an_ad_blocker(cx: &mut TestAppContext) {
    let (setup, _) = open_test_config_with_the_shipped_ad_blocker(cx);
    let running = setup.web.site_mods.running.borrow();
    let permissions = &running["ublock-origin-lite"].permissions;
    for needed in ["declarativeNetRequestWithHostAccess", "scripting"] {
        assert!(permissions.iter().any(|it| it == needed), "{permissions:?}");
    }
}

/// Playing one needs an account, so this looks at the rules. In WebKit, Spotify loads songs as
/// media from these addresses.
#[gpui::test]
fn the_ad_blocker_lets_spotify_play_songs(cx: &mut TestAppContext) {
    let (setup, _) = open_test_config_with_the_shipped_ad_blocker(cx);
    let rules = format!("{SHIPPED_AD_BLOCKER}/rulesets/main/ublock-filters.json");
    let rules: Vec<Value> = serde_json::from_str(&setup.folder.read(&rules)).unwrap();
    let replaced_on_spotify: Vec<&str> = rules
        .iter()
        .filter(|rule| rule["action"]["type"] == "redirect")
        .filter(|rule| {
            let websites = rule["condition"]["initiatorDomains"].as_array();
            websites.is_some_and(|it| it.iter().any(|website| website == "open.spotify.com"))
        })
        .filter_map(|rule| rule["condition"]["urlFilter"].as_str())
        .collect();
    for songs in ["||akamaized.net/audio/", "||scdn.co/audio/", "||spotifycdn.com/audio/"] {
        assert!(!replaced_on_spotify.contains(&songs), "{replaced_on_spotify:?}");
    }
    // Ads are still replaced.
    for ads in ["||scdn.co/mp3-ad/", "||adstudio-assets.scdn.co/"] {
        assert!(replaced_on_spotify.contains(&ads), "{replaced_on_spotify:?}");
    }
}

/// That they do stay away is also tested in tests/site_mods_in_webkit.rs.
#[gpui::test]
fn site_mods_stay_away_from_a_site(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let left_alone = || setup.web.site_mods.sites_left_alone.borrow().clone();
    assert!(left_alone().is_empty());
    let settings = r#"{ "config": "checklist", "siteMods": { "neverOn": ["example.com"] } }"#;
    setup.folder.write("setup/settings.json", settings);
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 0, "{text}");
    assert_eq!(left_alone(), ["example.com"]);
    let settings = r#"{ "config": "checklist" }"#;
    setup.folder.write("setup/settings.json", settings);
    assert_eq!(setup.ask_for_problems(cx).1, 0);
    assert!(left_alone().is_empty());
}

const ON_PAGE: Point<Pixels> = point(px(700.), px(400.));
const ON_LIST_OF_TABS: Point<Pixels> = point(px(60.), px(300.));
const NONE_HELD: Modifiers = Modifiers {
    control: false,
    alt: false,
    shift: false,
    platform: false,
    function: false,
};

/// The keys in a `shortcuts.json`, also those that are turned off.
fn read_keys(file: &str) -> BTreeSet<String> {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join(file);
    let shortcuts: Value = serde_json::from_str(&fs::read_to_string(file).unwrap()).unwrap();
    let keys = shortcuts.as_object().unwrap().keys();
    let not_keys = ["$schema", "shortcutsThatAlsoWorkInsideTerminals"];
    keys.filter(|key| !not_keys.contains(&key.as_str()))
        .cloned()
        .collect()
}

/// Presses a key of the list, and looks whether it does what the list says.
fn press_listed_shortcut(key: &str, setup: &Setup, cx: &mut VisualTestContext) {
    let shown = setup.find_shown_tab(cx).unwrap();
    let before = setup.web.open_tabs();
    let calls_before = setup.web.calls(shown).len();
    match key {
        "mouse-back" => press_side_button(NavigationDirection::Back, ON_PAGE, NONE_HELD, cx),
        "mouse-forward" => press_side_button(NavigationDirection::Forward, ON_PAGE, NONE_HELD, cx),
        _ => press_keys(key, cx),
    }
    let after = setup.web.open_tabs();
    let opened = || {
        assert_eq!(after.len(), before.len() + 1, "{key}");
        address_of_newest_tab(setup)
    };
    let asked_of_page = || setup.web.calls(shown)[calls_before..].to_vec();
    let place_of = |tab| before.iter().position(|open| *open == tab).unwrap();
    match key {
        "cmd-1" => assert_eq!(opened(), "load https://example.com"),
        "cmd-2" => assert!(opened().contains("Ordinary%20link")),
        "cmd-]" => assert!(asked_of_page().is_empty()),
        "cmd-t" => {
            assert!(is_floating_panel_open(cx));
            assert_eq!(after, before);
        }
        "cmd-f" => assert!(cx.debug_bounds(FIND_BOX).is_some()),
        "cmd-shift-j" => assert!(cx.debug_bounds(DOWNLOADS).is_some()),
        "cmd-g" | "cmd-shift-g" => {
            // The last of the three, or the second.
            let expected = if key == "cmd-g" { 8 } else { 16 };
            assert!(asked_of_page().is_empty());
            setup.web.set_text(shown, "needle, needle, needle");
            find("needle", cx);
            press_keys(key, cx);
            let scrolled = asked_of_page().pop().unwrap();
            assert_eq!(scrolled, format!("scroll to needle at {expected}"));
        }
        "cmd-w" => {
            assert!(!after.contains(&shown));
            assert_eq!(after.len(), before.len() - 1);
        }
        "cmd-shift-t" => {
            press_keys("cmd-w", cx);
            let left = setup.web.open_tabs().len();
            press_keys(key, cx);
            assert_eq!(setup.web.open_tabs().len(), left + 1);
        }
        "ctrl-tab" | "ctrl-shift-tab" => {
            let steps = if key == "ctrl-tab" {
                1
            } else {
                before.len() - 1
            };
            let expected = before[(place_of(shown) + steps) % before.len()];
            assert_eq!(setup.find_shown_tab(cx), Some(expected), "{key}");
        }
        "cmd-l" => {
            cx.simulate_input("typed.example");
            press_keys("enter", cx);
            assert_eq!(
                asked_of_page().last().unwrap(),
                "load https://typed.example"
            );
        }
        "cmd-shift-l" => assert_eq!(asked_of_page(), ["open native password manager"]),
        "cmd-shift-c" => {
            let address = "https://copied.example/a?b=c";
            setup.web.set_url(shown, address, cx);
            press_keys(key, cx);
            cx.run_until_parked();
            let copied = cx.update(|_, cx| cx.read_from_clipboard()?.text());
            assert_eq!(copied.as_deref(), Some(address));
        }
        "cmd-j" => {
            let shell = setup.terminals.newest();
            assert!(super::tests_of_terminals::has_keyboard(&shell, cx));
        }
        "cmd-s" => assert!(cx.debug_bounds("panel vertical-tabs").is_none()),
        "cmd-shift-b" => assert!(cx.debug_bounds("panel address-bar").is_none()),
        "cmd-=" | "cmd-+" => assert_eq!(asked_of_page(), ["zoom 1.1"]),
        "cmd--" => assert_eq!(asked_of_page(), ["zoom 0.9"]),
        "cmd-0" => assert_eq!(asked_of_page(), ["zoom 1"]),
        "cmd-r" => assert_eq!(asked_of_page(), ["reload"]),
        "cmd-[" | "mouse-back" => assert_eq!(asked_of_page(), ["back"]),
        "mouse-forward" => assert_eq!(asked_of_page(), ["forward"]),
        _ => panic!("{key} is in the list, but this test doesn't know what it should do"),
    }
}

#[gpui::test]
fn the_listed_shortcuts_work(cx: &mut TestAppContext) {
    let ours = read_keys("test-config/configs/checklist/shortcuts.json");
    let shipped = read_keys("shortcuts.json");
    for key in ours.union(&shipped) {
        let mut cx = cx.new_app();
        let (setup, cx) = open_test_config(&mut cx);
        stop_motion(cx);
        // So that the next tab and the previous one are different.
        open_new_tabs(2, cx);
        press_listed_shortcut(key, &setup, cx);
        assert_eq!(setup.ask_for_problems(cx).1, 0);
    }

    // The list on screen has exactly these keys.
    let (setup, cx) = open_test_config(cx);
    let listed = read_from("hooks-checklist", "shortcuts", &setup, cx);
    let keys_of = |group: usize| -> BTreeSet<String> {
        let shortcuts = listed[group]["shortcuts"].as_array().unwrap().iter();
        let keys = shortcuts.map(|shortcut| shortcut["key"].as_str().unwrap().to_string());
        keys.collect()
    };
    assert_eq!(keys_of(0), ours);
    // Those that the test config changes are only in its own list.
    assert_eq!(keys_of(1), shipped.difference(&ours).cloned().collect());
}

#[gpui::test]
fn go_back_with_the_side_of_the_mouse(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let tab = setup.find_shown_tab(cx).unwrap();
    let before = setup.web.calls(tab).len();
    press_side_button(NavigationDirection::Back, ON_PAGE, NONE_HELD, cx);
    press_side_button(NavigationDirection::Forward, ON_LIST_OF_TABS, NONE_HELD, cx);
    assert_eq!(setup.web.calls(tab)[before..], ["back", "forward"]);
}

/// What macOS does then needs a person, and which fields have a key is tested in
/// tests/site_mods_in_webkit.rs.
#[gpui::test]
fn the_native_password_manager_opens_on_a_login_field(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let page = press_open_test_page(&setup, cx);
    assert!(address_of_newest_tab(&setup).contains("current-password"));
    // The page gets the keyboard, or macOS would fill the address bar.
    press_keys("cmd-l", cx);
    press_keys("cmd-shift-l", cx);
    cx.simulate_input("typed.example");
    press_keys("enter", cx);
    let last_call = setup.web.calls(page).pop().unwrap();
    assert_eq!(last_call, "open native password manager");
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

/// Returns what was in the file before.
fn add_shortcut(setup: &Setup, line: &str) -> String {
    let before = setup.folder.read("setup/configs/checklist/shortcuts.json");
    let after = before.replacen('{', &format!("{{ {line},"), 1);
    setup
        .folder
        .write("setup/configs/checklist/shortcuts.json", &after);
    before
}

#[gpui::test]
fn add_a_shortcut_of_your_own(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    press_keys("cmd-3", cx);
    assert_eq!(setup.web.open_tabs().len(), 1);
    add_shortcut(&setup, r#""cmd-3": "tab-opener.openNewTab""#);
    wait_until_saves_are_noticed(cx);
    press_keys("cmd-3", cx);
    assert_eq!(setup.web.open_tabs().len(), 2);
    // The shipped ones still work.
    open_new_tabs(1, cx);
    assert_eq!(setup.web.open_tabs().len(), 3);
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

#[gpui::test]
fn turn_a_shortcut_off(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    assert!(setup.find_shown_tab(cx).is_some());
    let before = add_shortcut(&setup, r#""cmd-r": null"#);
    wait_until_saves_are_noticed(cx);
    assert!(setup.find_shown_tab(cx).is_none(), "it still reloads");
    setup
        .folder
        .write("setup/configs/checklist/shortcuts.json", &before);
    wait_until_saves_are_noticed(cx);
    assert!(setup.find_shown_tab(cx).is_some());
}

#[gpui::test]
fn a_wrong_shortcut_is_explained(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    assert!(cx.debug_bounds("shortcuts-problems").is_none());
    let before = add_shortcut(&setup, r#""cmd-3": "tab-opener.openNewTap""#);
    wait_until_saves_are_noticed(cx);
    assert!(cx.debug_bounds("shortcuts-problems").is_some());
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 1);
    for expected in [
        "setup/configs/checklist/shortcuts.json: \"cmd-3\": ",
        "has no action \"openNewTap\". It has: openNewTab, openTypedText",
    ] {
        assert!(text.contains(expected), "{expected}: {text}");
    }
    open_new_tabs(1, cx);
    assert_eq!(setup.web.open_tabs().len(), 2);
    setup
        .folder
        .write("setup/configs/checklist/shortcuts.json", &before);
    wait_until_saves_are_noticed(cx);
    assert!(cx.debug_bounds("shortcuts-problems").is_none());
}

#[gpui::test]
fn switch_tabs_in_the_order_you_see(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    open_new_tabs(2, cx);
    wait_until_saves_are_noticed(cx);
    let tabs = setup.web.open_tabs();
    let (first, below_second) = (middle_of_row(0), middle_of_row(1) + 7.);
    drag_to(
        point(px(60.), px(first)),
        point(px(60.), px(below_second)),
        cx,
    );
    wait_until_saves_are_noticed(cx);
    // The list is 1, 0, 2 now.
    for (key, expected) in [
        ("cmd-3", tabs[2]), // Nothing.
        ("ctrl-tab", tabs[1]),
        ("ctrl-tab", tabs[0]),
        ("ctrl-tab", tabs[2]),
        ("ctrl-shift-tab", tabs[0]),
        ("ctrl-shift-tab", tabs[1]),
        ("ctrl-shift-tab", tabs[2]),
    ] {
        press_keys(key, cx);
        assert_eq!(setup.find_shown_tab(cx), Some(expected), "{key}");
    }
}

#[gpui::test]
fn ctrl_tab_goes_back_through_the_tabs_you_viewed_last(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let lines = r#""ctrl-tab": { "action": "tab-organizer.showNextRecentlyViewedTab",
        "whenModifiersAreReleased": "tab-organizer.stopGoingThroughRecentlyViewedTabs" },
        "ctrl-shift-tab": { "action": "tab-organizer.showPreviousRecentlyViewedTab",
        "whenModifiersAreReleased": "tab-organizer.stopGoingThroughRecentlyViewedTabs" }"#;
    let before = add_shortcut(&setup, lines);
    wait_until_saves_are_noticed(cx);
    for _ in 0..2 {
        wait_a_moment();
        open_new_tabs(1, cx);
    }
    let tabs = setup.web.open_tabs();
    assert_eq!(tabs.len(), 3);
    assert_eq!(setup.find_shown_tab(cx), Some(tabs[2]));
    hold_ctrl_and_press(&["ctrl-tab"], &setup, cx);
    assert_eq!(setup.find_shown_tab(cx), Some(tabs[1]));
    hold_ctrl_and_press(&["ctrl-tab"], &setup, cx);
    assert_eq!(setup.find_shown_tab(cx), Some(tabs[2]));
    // Each press shows its tab, and the ones passed don't count as viewed: now 0, 2, 1.
    let shown = hold_ctrl_and_press(&["ctrl-tab", "ctrl-tab"], &setup, cx);
    assert_eq!(shown, [Some(tabs[1]), Some(tabs[0])]);
    let shown = hold_ctrl_and_press(&["ctrl-shift-tab"], &setup, cx);
    assert_eq!(shown, [Some(tabs[1])]);

    // Now 1, 0, 2. Switching to another app ends the hold, as letting go would.
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    hold_modifiers(Modifiers::control(), cx);
    press_keys("ctrl-tab", cx);
    assert_eq!(setup.find_shown_tab(cx), Some(tabs[0]));
    cx.deactivate_window();
    assert_eq!(setup.find_shown_tab(cx), Some(tabs[0]));
    // So the next press starts again from it: 0, 1, 2.
    let shown = hold_ctrl_and_press(&["ctrl-tab"], &setup, cx);
    assert_eq!(shown, [Some(tabs[1])]);
    hold_ctrl_and_press(&["ctrl-tab"], &setup, cx);
    assert_eq!(setup.find_shown_tab(cx), Some(tabs[0]));
    assert_eq!(setup.ask_for_problems(cx).1, 0);

    // Without the lines, Ctrl+Tab follows the list again.
    setup
        .folder
        .write("setup/configs/checklist/shortcuts.json", &before);
    wait_until_saves_are_noticed(cx);
    press_keys("ctrl-tab", cx);
    assert_eq!(setup.find_shown_tab(cx), Some(tabs[1]));
}

#[gpui::test]
fn jump_to_the_address_bar(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let tab = setup.web.open_tabs()[0];
    // Twice, because the second time the field has the keyboard already.
    for (keys, address) in [
        ("cmd-l", "first.example"),
        ("cmd-l cmd-l", "second.example"),
    ] {
        press_keys(keys, cx);
        cx.simulate_input(address);
        press_keys("enter", cx);
        let calls = setup.web.calls(tab);
        assert_eq!(calls.last().unwrap(), &format!("load https://{address}"));
    }
}

/// An answer that the test can read once it was given.
fn wait_for_answer<Answer: Default + 'static>() -> (WaitingAnswer<Answer>, Rc<RefCell<Vec<Answer>>>)
{
    let given: Rc<RefCell<Vec<Answer>>> = Rc::default();
    let heard = given.clone();
    let answer = WaitingAnswer::new(move |answer| heard.borrow_mut().push(answer));
    (answer, given)
}

fn ask(setup: &Setup, site: &str, asks: Asks, cx: &mut VisualTestContext) {
    let site = site.into();
    setup.web.ask(PageQuestion { site, asks }, cx);
}

#[track_caller]
fn assert_dialog(title: &str, message: &str, cx: &VisualTestContext) {
    assert_eq!(cx.pending_prompt(), Some((title.into(), message.into())));
}

fn press_in_dialog(button: &str, cx: &mut VisualTestContext) {
    cx.simulate_prompt_answer(button);
    cx.run_until_parked();
}

pub(super) const DOWNLOADS: &str = "panel floating downloads-list";
const FILE_URL: &str = "https://example.com/files/report.txt";

/// Starts a download. Returns its ID in the web engine.
fn send_file(setup: &Setup, name: &str, cx: &mut VisualTestContext) -> Uuid {
    let tab = newest_tab(setup);
    setup.web.files.send(tab, FILE_URL, name, Some(20), cx)
}

/// Answers the save dialog, which must have opened in the Downloads folder.
pub(super) fn save_as(file: Option<&Path>, setup: &Setup, cx: &mut VisualTestContext) {
    assert!(cx.did_prompt_for_new_path());
    let usual = setup.folder.path().join("home/Downloads");
    cx.simulate_new_path_selection(|folder| {
        assert_eq!(folder, usual);
        file.map(Into::into)
    });
    cx.run_until_parked();
}

/// What is in the folder for files that aren't complete, and in Downloads.
fn list_files(setup: &Setup) -> [Vec<String>; 2] {
    ["data/unfinished-downloads", "home/Downloads"].map(|folder| {
        let files = fs::read_dir(setup.folder.path().join(folder));
        let files = files.into_iter().flatten().map(|file| file.unwrap());
        let mut names: Vec<_> = files
            .map(|file| file.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    })
}

/// The middle of the only row of the list, if that is a file that has ended.
pub(super) const ONLY_ROW: f32 = 40.;

/// Presses a button at the right end of the only row, counted from the right.
pub(super) fn press_in_only_row(number: usize, cx: &mut VisualTestContext) {
    let list = bounds_of(DOWNLOADS, cx);
    let from_right = 32. + 30. * number as f32;
    click_in(
        DOWNLOADS,
        f32::from(list.size.width) - from_right,
        ONLY_ROW,
        cx,
    );
    wait_until_saves_are_noticed(cx);
}

fn read_ended_downloads(setup: &Setup, cx: &mut VisualTestContext) -> Vec<Value> {
    let ended = read_from("downloads", "endedDownloads", setup, cx);
    ended.as_array().unwrap().clone()
}

/// Real files are tested in tests/site_mods_in_webkit.rs, with a real browser.
#[gpui::test]
fn download_a_file(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    press_open_test_page(&setup, cx);
    assert!(address_of_newest_tab(&setup).contains("download%3D%22Describe%20test.txt%22"));
    let elsewhere = setup.folder.path().join("home/Documents");
    fs::create_dir_all(&elsewhere).unwrap();
    for (folder, name) in [("home/Downloads", "a.txt"), ("home/Documents", "b.txt")] {
        let id = send_file(&setup, name, cx);
        // It arrives while you choose, however long that takes, but nowhere you can see.
        setup.web.files.receive(id, "It");
        let before = list_files(&setup)[1].clone();
        cx.executor().advance_clock(Duration::from_secs(600));
        cx.run_until_parked();
        assert!(!setup.web.files.look_at(id).is_stopped);
        assert_eq!(list_files(&setup)[1], before);
        let file = setup.folder.path().join(folder).join(name);
        save_as(Some(&file), &setup, cx);
        // Then you see that it isn't complete.
        let unfinished = setup
            .folder
            .path()
            .join(folder)
            .join(format!("{name}.download"));
        setup.web.files.receive(id, "It wo");
        wait_until_saves_are_noticed(cx);
        assert_eq!(fs::read_to_string(&unfinished).unwrap(), "It wo");
        assert!(!file.exists());
        setup.web.files.finish(id, "It works.", cx);
        wait_until_saves_are_noticed(cx);
        assert!(!unfinished.exists());
        assert_eq!(fs::read_to_string(file).unwrap(), "It works.");
    }
    assert_eq!(list_files(&setup), [vec![], vec!["a.txt".to_string()]]);
    let ended = read_ended_downloads(&setup, cx);
    assert_eq!(ended.len(), 2);
    assert_eq!(ended[0]["fileName"], "b.txt");
    assert_eq!(ended[0]["url"], FILE_URL);
    assert_eq!(
        (&ended[0]["bytes"], &ended[0]["state"]),
        (&9.into(), &"finished".into())
    );
}

#[gpui::test]
fn replace_a_file(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    setup.folder.write("home/Downloads/a.txt", "old");
    let file = setup.folder.path().join("home/Downloads/a.txt");
    let id = send_file(&setup, "a.txt", cx);
    save_as(Some(&file), &setup, cx);
    setup.web.files.receive(id, "ne");
    wait_until_saves_are_noticed(cx);
    // The old one stays until the new one is complete.
    assert_eq!(setup.folder.read("home/Downloads/a.txt"), "old");
    setup.web.files.finish(id, "new", cx);
    wait_until_saves_are_noticed(cx);
    assert_eq!(setup.folder.read("home/Downloads/a.txt"), "new");
    assert_eq!(list_files(&setup), [vec![], vec!["a.txt".to_string()]]);
}

#[gpui::test]
fn cancel_the_save_dialog(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let id = send_file(&setup, "a.txt", cx);
    setup.web.files.receive(id, "It");
    save_as(None, &setup, cx);
    wait_until_saves_are_noticed(cx);
    assert!(setup.web.files.look_at(id).is_stopped);
    assert_eq!(list_files(&setup), [vec![], vec![]] as [Vec<String>; 2]);
    assert!(cx.debug_bounds(DOWNLOADS).is_none());
    assert_eq!(read_ended_downloads(&setup, cx).len(), 0);
    assert_ticked(&[], &setup, cx);
}

#[gpui::test]
fn the_list_opens_when_a_download_starts(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let save = |name: &str, cx: &mut VisualTestContext| {
        let id = send_file(&setup, name, cx);
        let file = setup.folder.path().join("home/Downloads").join(name);
        save_as(Some(&file), &setup, cx);
        id
    };
    let first = send_file(&setup, "first.txt", cx);
    assert!(cx.debug_bounds(DOWNLOADS).is_none());
    let file = setup.folder.path().join("home/Downloads/first.txt");
    save_as(Some(&file), &setup, cx);
    assert!(cx.debug_bounds(DOWNLOADS).is_some());
    press_keys("escape", cx);
    assert!(cx.debug_bounds(DOWNLOADS).is_none());
    // It stays closed, whatever the first one does.
    setup.web.files.receive(first, "half");
    wait_until_saves_are_noticed(cx);
    assert!(cx.debug_bounds(DOWNLOADS).is_none());
    save("second.txt", cx);
    assert!(cx.debug_bounds(DOWNLOADS).is_some());
    press_keys("escape", cx);
    setup.web.files.finish(first, "whole", cx);
    wait_until_saves_are_noticed(cx);
    assert!(cx.debug_bounds(DOWNLOADS).is_none());
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

#[gpui::test]
fn the_list_opens_without_the_address_bar(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    stop_motion(cx);
    press_keys("cmd-shift-b", cx);
    assert!(cx.debug_bounds("panel address-bar").is_none());
    send_file(&setup, "a.txt", cx);
    let file = setup.folder.path().join("home/Downloads/a.txt");
    save_as(Some(&file), &setup, cx);
    assert!(cx.debug_bounds(DOWNLOADS).is_some());
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

/// Lets this much time pass, and draws every frame that was asked for meanwhile. Returns
/// whether something still moves.
pub(super) fn watch_for(milliseconds: u64, cx: &mut VisualTestContext) -> bool {
    let mut still_moves = false;
    for _ in 0..milliseconds / 16 {
        cx.executor().advance_clock(Duration::from_millis(16));
        still_moves = cx.update(|window, cx| window.simulate_next_frame(cx)) > 0;
        cx.run_until_parked();
    }
    still_moves
}

const TURNING: &str = "turning icons/rotate-cw.svg";
const LANDING: &str = "landing icons/rotate-cw.svg";
const STILL: &str = "still icons/rotate-cw.svg";

/// How it moves is tested in rotating_icon.rs. No frame is asked for meanwhile, so this looks at
/// which part of its motion is drawn.
#[gpui::test]
fn the_reload_button_turns_while_a_page_loads(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let first = setup.web.open_tabs()[0];
    setup.web.set_title(first, "Ready", cx);
    watch_for(2000, cx);
    assert!(!watch_for(100, cx));
    assert!(cx.debug_bounds(STILL).is_some());
    assert!(cx.debug_bounds(TURNING).is_none());
    setup.web.pages_keep_loading.set(true);
    open_new_tabs(1, cx);
    watch_for(5000, cx);
    assert!(cx.debug_bounds(TURNING).is_some());
    // It can be pressed meanwhile.
    let tab = newest_tab(&setup);
    click_in("panel address-bar", 86., 22., cx);
    assert_eq!(setup.web.calls(tab).last().unwrap(), "reload");
    setup.web.set_title(tab, "Ready", cx);
    watch_for(100, cx);
    assert!(cx.debug_bounds(LANDING).is_some());
    assert!(cx.debug_bounds(TURNING).is_none());
    assert!(!watch_for(2100, cx));
    assert!(cx.debug_bounds(LANDING).is_none());
    assert!(cx.debug_bounds(STILL).is_some());
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

/// The reload button has its own icon inside Rust. This is the other way to turn one, and a mod
/// asks for it with state of its own.
#[gpui::test]
fn a_mod_shows_that_it_is_busy(cx: &mut TestAppContext) {
    const PANEL: &str = "panel component-library-panel";
    const ICON: &str = "icons/loader-circle.svg";
    let (setup, cx) = open_test_config(cx);
    assert!(cx.debug_bounds(&*format!("still {ICON}").leak()).is_some());
    for parts in [["turning"].as_slice(), &["landing", "still"]] {
        click_in(PANEL, 202., 24., cx);
        for part in parts {
            let name = format!("{part} {ICON}").leak();
            assert!(cx.debug_bounds(name).is_some(), "{part}");
            watch_for(2200, cx);
        }
    }
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

const IMAGES_PANEL: &str = "panel config-images-panel";

#[gpui::test]
fn a_mod_shows_images_of_the_config(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    assert!(cx.debug_bounds("image four-squares.svg").is_some());
    let arrow = bounds_of("image buttons/back.png", cx);
    assert_eq!(arrow.size, size(px(32.), px(32.)));
    let tab = setup.web.open_tabs()[0];
    let press_arrow = |cx: &mut VisualTestContext| {
        click(arrow.center(), cx);
        setup.web.calls(tab).last().cloned()
    };
    assert_ne!(press_arrow(cx).as_deref(), Some("back"));
    setup.web.set_ways_to_go(tab, (true, false), cx);
    assert_eq!(press_arrow(cx).as_deref(), Some("back"));
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 0, "{text}");
}

/// An agent copies it, and changes only the name.
#[gpui::test]
fn the_button_made_of_a_picture_in_the_guide_works(cx: &mut TestAppContext) {
    let guide = include_str!("../../.claude/skills/change-mod-writing/SKILL.md");
    let (_, section) = guide.split_once("### Images").unwrap();
    let (_, example) = section.split_once("```js").unwrap();
    let (render_back_button, _) = example.split_once("```").unwrap();
    let code = format!(
        r#"import {{ View, div }} from "gpui-kit";
import {{ getShownTab, goBackInTab }} from "core/tabs";
import {{ getTheme }} from "core/theme";
import {{ Image }} from "core/ui";
export default class extends View {{
  render() {{ return div().size_full().child(this.renderBackButton()); }}
  {render_back_button}
}}"#
    );
    let (setup, cx) = open_test_config(cx);
    setup.write_mod("config-images-panel", &code);
    wait_until_saves_are_noticed(cx);
    let picture = bounds_of("image buttons/back.png", cx);
    assert_eq!(picture.size, size(px(20.), px(20.)));
    let tab = setup.web.open_tabs()[0];
    setup.web.set_ways_to_go(tab, (true, false), cx);
    click(picture.center(), cx);
    assert_eq!(setup.web.calls(tab).last().unwrap(), "back");
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 0, "{text}");
}

#[gpui::test]
fn an_image_that_is_not_there_is_explained(cx: &mut TestAppContext) {
    const GRAY_BOX: &str = "gray box of image four-squares.svg";
    let (setup, cx) = open_test_config(cx);
    let images = setup.folder.path().join("setup/configs/checklist/images");
    let (image, elsewhere) = (images.join("four-squares.svg"), images.join("away.svg"));
    fs::rename(&image, &elsewhere).unwrap();
    wait_until_saves_are_noticed(cx);
    // The second one has a size, so its gray box has it too.
    assert_eq!(bounds_of(GRAY_BOX, cx).size, size(px(36.), px(36.)));
    assert!(cx.debug_bounds("image four-squares.svg").is_none());
    let panel = bounds_of(IMAGES_PANEL, cx);
    assert!(panel.contains(&bounds_of("image buttons/back.png", cx).center()));
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 1, "{text}");
    let expected = format!("config-images-panel: there is no image {}", image.display());
    assert!(text.contains(&expected), "{text}");

    // Its mod wasn't saved, and still it is right again.
    fs::rename(&elsewhere, &image).unwrap();
    wait_until_saves_are_noticed(cx);
    assert!(cx.debug_bounds("image four-squares.svg").is_some());
    assert!(cx.debug_bounds(GRAY_BOX).is_none());
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 0, "{text}");
}

#[gpui::test]
fn a_mod_copies_the_path_of_the_setup_folder(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    click_in("panel component-library-panel", 274., 24., cx);
    let folder = setup.folder.path().join("setup");
    let copied = cx.update(|_, cx| cx.read_from_clipboard()?.text());
    assert_eq!(copied.as_deref(), folder.to_str());
    // It goes where Cmd+V looks.
    click(bounds_of("panel address-bar", cx).center(), cx);
    press_keys("cmd-a", cx);
    press_keys("cmd-v", cx);
    press_keys("enter", cx);
    wait_until_saves_are_noticed(cx);
    let opened = setup.web.calls(newest_tab(&setup)).pop().unwrap();
    assert!(opened.contains("setup"), "{opened}");
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

#[gpui::test]
fn the_page_about_modifying_the_browser_opens_from_the_menu(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    open_page_from_menu(cx);
    // That every button copies the right text is tested beside this, in each default.
    let copied = copy_what_is_at_the_right(cx);
    assert!(copied.len() > 4, "{copied:?}");
    assert!(copied.is_subset(&list_everything_to_copy(&setup)));
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

#[gpui::test]
fn check_for_updates_opens_the_website(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    for opened in 1..=2 {
        let tabs = setup.web.open_tabs().len();
        choose_menu_item("Describe", "Check for Updates…", cx);
        assert_eq!(setup.web.open_tabs().len(), tabs + 1, "time {opened}");
        let calls = setup.web.calls(newest_tab(&setup));
        let website = "https://describebrowser.com";
        assert!(calls.iter().any(|call| call.contains(website)), "{calls:?}");
    }
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

/// As when you click a link in Mail while Describe is the default browser: each in a new tab,
/// which is shown.
#[gpui::test]
fn a_link_from_another_app_opens_in_a_new_tab(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    for link in ["https://example.com/", "https://example.com/"] {
        let tabs = setup.web.open_tabs().len();
        setup
            .links_from_other_apps
            .unbounded_send(link.into())
            .unwrap();
        cx.run_until_parked();
        assert_eq!(setup.web.open_tabs().len(), tabs + 1);
        let newest = newest_tab(&setup);
        assert_eq!(setup.find_shown_tab(cx), Some(newest));
        let calls = setup.web.calls(newest);
        assert!(calls.iter().any(|call| call.contains(link)), "{calls:?}");
    }
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

/// macOS asks the user, so the test only checks that it is asked.
#[gpui::test]
fn make_describe_the_default_browser(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    choose_menu_item("Tabs", "Make Describe the Default Browser…", cx);
    assert_eq!(setup.asked_to_become_default_browser.get(), 1);
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

/// One that came while the browser was asking a new user how to start opens once there is a
/// browser, after the first tab.
#[gpui::test]
fn a_link_from_before_the_browser_had_started_opens_once_it_has(cx: &mut TestAppContext) {
    let folder = TemporaryFolder::new();
    folder.write(NEW_USER, "");
    let (setup, cx) = open_in(folder, cx);
    let link = "https://example.com/from-mail";
    setup
        .links_from_other_apps
        .unbounded_send(link.into())
        .unwrap();
    cx.run_until_parked();
    assert!(setup.web.open_tabs().is_empty());
    click(bounds_of("template vertical-tabs", cx).center(), cx);
    cx.run_until_parked();
    let newest = newest_tab(&setup);
    assert_eq!(setup.find_shown_tab(cx), Some(newest));
    let calls = setup.web.calls(newest);
    assert!(calls.iter().any(|call| call.contains(link)), "{calls:?}");
}

#[gpui::test]
fn back_and_forward_fade_when_there_is_nowhere_to_go(cx: &mut TestAppContext) {
    const BACK: f32 = 22.;
    const FORWARD: f32 = 54.;
    let (setup, cx) = open_test_config(cx);
    let first = setup.web.open_tabs()[0];
    // A faded button does nothing.
    let assert_works = |tab, expected: &[&str], cx: &mut VisualTestContext| {
        let before = setup.web.calls(tab).len();
        for x in [BACK, FORWARD] {
            click_in("panel address-bar", x, 22., cx);
        }
        assert_eq!(setup.web.calls(tab)[before..], *expected);
    };
    assert_works(first, &[], cx);
    setup.web.set_ways_to_go(first, (true, false), cx);
    assert_works(first, &["back"], cx);
    setup.web.set_ways_to_go(first, (false, true), cx);
    assert_works(first, &["forward"], cx);
    // Each tab has its own.
    open_new_tabs(1, cx);
    assert_works(newest_tab(&setup), &[], cx);
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

#[gpui::test]
fn buttons_work_in_another_mod(cx: &mut TestAppContext) {
    const PANEL: &str = "panel component-library-panel";
    let (setup, cx) = open_test_config(cx);
    press_keys("cmd-shift-b", cx);
    let tab = setup.web.open_tabs()[0];
    setup.web.set_ways_to_go(tab, (true, true), cx);
    let before = setup.web.calls(tab).len();
    for x in [26., 58., 94.] {
        click_in(PANEL, x, 24., cx);
    }
    let right = f32::from(bounds_of(PANEL, cx).size.width);
    let own_reload = right - 80.;
    click_in(PANEL, own_reload, 24., cx);
    let expected = ["back", "forward", "reload", "reload"];
    assert_eq!(setup.web.calls(tab)[before..], expected);
    click_in(PANEL, 166., 24., cx);
    assert!(cx.debug_bounds(DOWNLOADS).is_some());
    press_keys("escape", cx);
    setup.web.pages_keep_loading.set(true);
    click_in(PANEL, 130., 24., cx);
    assert_eq!(setup.web.open_tabs().len(), 2);
    // The copy does what was changed in it.
    let tab = newest_tab(&setup);
    let before = setup.web.calls(tab).len();
    click_in(PANEL, own_reload, 24., cx);
    assert_eq!(setup.web.calls(tab).len(), before);
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

/// An agent copies what the guide says, so its example must work as it is. And it learns what
/// `.rotates()` takes from the error, if it guesses wrong.
#[gpui::test]
fn the_rotating_icon_in_the_guide_works(cx: &mut TestAppContext) {
    const PANEL: &str = "panel vertical-tabs";
    let guide = include_str!("../../.claude/skills/change-mod-writing/SKILL.md");
    let (_, section) = guide.split_once("### Rotating an icon").unwrap();
    let (section, _) = section.split_once("\n### ").unwrap();
    let (_, example) = section.split_once("```js").unwrap();
    let (icon, _) = example.split_once("```").unwrap();
    let write = |icon: &str| {
        format!(
            r##"import {{ View, div }} from "gpui-kit";
import {{ v_flex }} from "gpui-base";
import {{ Icon, IconButton }} from "core/ui";
export default class extends View {{
  init() {{ this.isLoading = false; }}
  render() {{
    return v_flex().size_full()
      .child(div().id("change").w_full().h(40).on_click((event, cx) => {{
        this.isLoading = !this.isLoading;
        cx.notify();
      }}))
      .child({icon});
  }}
}}"##
        )
    };
    let (setup, cx) = open(None, cx);
    let save = |icon: &str, cx: &mut VisualTestContext| {
        setup.write_mod("vertical-tabs", &write(icon));
        wait_until_saves_are_noticed(cx);
        setup.take_problems()
    };
    assert_eq!(save(icon, cx), [""; 0]);
    click_in(PANEL, 100., 20., cx);
    assert!(cx.debug_bounds("turning icons/loader-circle.svg").is_some());

    // Each button and icon turns by itself, its icon is in its middle, and it can stop at once.
    let others = r#"IconButton.new("a", "loader-circle").rotates(this.isLoading, 1600, "none"))
      .child(Icon.new("rotate-cw").id("own").size(30).rotates(!this.isLoading, undefined, "ease-out")"#;
    assert_eq!(save(others, cx), [""; 0]);
    let turning = bounds_of("turning icons/rotate-cw.svg", cx);
    assert_eq!(turning.size.width, px(30.));
    let button_icon = bounds_of("still icons/loader-circle.svg", cx);
    assert_eq!(button_icon.size.width, px(18.));
    let left = bounds_of(PANEL, cx).left();
    assert_eq!(button_icon.center().x - left, px(18.));
    click_in(PANEL, 100., 20., cx);
    assert!(cx.debug_bounds("landing icons/rotate-cw.svg").is_some());
    assert!(cx.debug_bounds("turning icons/loader-circle.svg").is_some());
    click_in(PANEL, 100., 20., cx);
    assert!(cx.debug_bounds("still icons/loader-circle.svg").is_some());
    for (reduced, expected) in [(true, "still"), (false, "turning")] {
        cx.update(|_, cx| cx.set_reduce_motion(reduced));
        cx.run_until_parked();
        let name = format!("{expected} icons/rotate-cw.svg").leak();
        assert!(cx.debug_bounds(name).is_some(), "{name}");
    }

    for (wrong, expected) in [
        (
            "rotates(true, 100)",
            "from 200 to 3600000 milliseconds, not 100",
        ),
        ("rotates(true, 1e300)", "from 200 to 3600000 milliseconds"),
        ("rotates(true, 800, \"bounce\")", "`ease-out`, `none`"),
        ("rotates(\"yes\")", "boolean"),
        (
            "rotates(true, { duration: 900 })",
            "unsupported argument type",
        ),
        ("turning(true)", "turning"),
    ] {
        let problems = save(&format!("Icon.new(\"rotate-cw\").{wrong}"), cx).join("\n");
        assert!(problems.contains(expected), "{wrong}: {problems}");
    }
    let problems = save("Icon.new(\"loader-circel\")", cx).join("\n");
    assert!(problems.contains("loader-circel"), "{problems}");
}

#[gpui::test]
fn cancel_a_running_download(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let id = send_file(&setup, "a.txt", cx);
    let file = setup.folder.path().join("home/Downloads/a.txt");
    save_as(Some(&file), &setup, cx);
    setup.web.files.receive(id, "half");
    wait_until_saves_are_noticed(cx);
    press_in_only_row(0, cx);
    assert!(setup.web.files.look_at(id).is_stopped);
    assert_eq!(list_files(&setup), [vec![], vec![]] as [Vec<String>; 2]);
    assert_eq!(read_ended_downloads(&setup, cx).len(), 0);
    assert_ticked(&["a_started_download_is_heard"], &setup, cx);
}

#[gpui::test]
fn open_the_list_with_its_button(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let id = send_file(&setup, "a.txt", cx);
    let file = setup.folder.path().join("home/Downloads/a.txt");
    save_as(Some(&file), &setup, cx);
    setup.web.files.finish(id, "whole", cx);
    wait_until_saves_are_noticed(cx);
    press_keys("escape", cx);
    assert!(cx.debug_bounds(DOWNLOADS).is_none());
    let bar = bounds_of("panel address-bar", cx);
    click(point(bar.right() - px(20.), bar.center().y), cx);
    assert!(cx.debug_bounds(DOWNLOADS).is_some());

    press_in_only_row(1, cx);
    assert_eq!(*setup.shown_files.borrow(), std::slice::from_ref(&file));
    // One that has gone isn't a mistake of the mod.
    fs::remove_file(&file).unwrap();
    press_in_only_row(1, cx);
    assert_eq!(setup.shown_files.borrow().len(), 1);
    assert_eq!(setup.ask_for_problems(cx).1, 0);
    fs::write(&file, "whole").unwrap();
    // The row is taller now, because it says that the file has gone.
    press_in_only_row(0, cx);
    assert!(file.exists());
    assert_eq!(read_ended_downloads(&setup, cx).len(), 0);
}

#[gpui::test]
fn find_a_download_after_a_restart(cx: &mut TestAppContext) {
    let mut first = cx.new_app();
    let (setup, window) = open_test_config(&mut first);
    let id = send_file(&setup, "a.txt", window);
    let file = setup.folder.path().join("home/Downloads/a.txt");
    save_as(Some(&file), &setup, window);
    setup.web.files.finish(id, "whole", window);
    wait_until_saves_are_noticed(window);
    // What a crash would leave.
    setup.folder.write("data/unfinished-downloads/left", "half");
    let (setup, cx) = open_again(setup, cx);
    assert!(list_files(&setup)[0].is_empty());
    press_keys("cmd-shift-j", cx);
    press_in_only_row(1, cx);
    assert_eq!(*setup.shown_files.borrow(), [file]);
    let ended = read_ended_downloads(&setup, cx);
    assert_eq!(ended.len(), 1);
    assert_eq!(ended[0]["fileName"], "a.txt");
}

const FILE_FOR_A_FOLDER: &str = "Describe folder test.txt";

#[gpui::test]
fn a_mod_chooses_the_folder_of_a_file(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    press_open_test_page(&setup, cx);
    assert!(address_of_newest_tab(&setup).contains("Describe%20folder%20test.txt"));
    for contents in ["first", "second"] {
        let id = send_file(&setup, FILE_FOR_A_FOLDER, cx);
        assert!(!cx.did_prompt_for_new_path());
        assert!(cx.debug_bounds(DOWNLOADS).is_some());
        setup.web.files.finish(id, contents, cx);
        wait_until_saves_are_noticed(cx);
    }
    let folder = "home/Downloads/Describe test";
    for (name, contents) in [("", "first"), (" 2", "second")] {
        let file = format!("{folder}/Describe folder test{name}.txt");
        assert_eq!(setup.folder.read(&file), contents);
    }
    let steps = [
        TEST_PAGE,
        "a_mod_chooses_the_folder_of_a_file",
        "a_started_download_is_heard",
        "a_finished_download_is_heard",
    ];
    assert_ticked(&steps, &setup, cx);
}

/// Not before you have chosen a place.
#[gpui::test]
fn a_started_download_is_heard(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let chosen = send_file(&setup, "a.txt", cx);
    let file = setup.folder.path().join("home/Downloads/a.txt");
    save_as(Some(&file), &setup, cx);
    let waiting = send_file(&setup, "b.txt", cx);
    assert_ne!(chosen, waiting);
    let lines = read_from("hook-log", "list", &setup, cx);
    let lines = lines.as_array().unwrap().iter();
    let started = lines.filter(|line| line["name"] == "download.onStart");
    let started: Vec<_> = started.map(|line| line["details"].to_string()).collect();
    assert_eq!(started.len(), 1, "{started:?}");
    assert!(started[0].contains("a.txt"), "{started:?}");
}

#[gpui::test]
fn a_finished_download_is_heard(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let id = send_file(&setup, "a.txt", cx);
    let file = setup.folder.path().join("home/Downloads/a.txt");
    save_as(Some(&file), &setup, cx);
    setup.web.files.finish(id, "whole", cx);
    wait_until_saves_are_noticed(cx);
    assert_ticked(
        &[
            "a_started_download_is_heard",
            "a_finished_download_is_heard",
        ],
        &setup,
        cx,
    );
}

#[gpui::test]
fn a_failed_download_is_heard(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let id = send_file(&setup, "a.txt", cx);
    let file = setup.folder.path().join("home/Downloads/a.txt");
    save_as(Some(&file), &setup, cx);
    setup.web.files.receive(id, "half");
    setup.web.files.fail(id, "The connection was lost.", cx);
    wait_until_saves_are_noticed(cx);
    assert_eq!(list_files(&setup), [vec![], vec![]] as [Vec<String>; 2]);
    let ended = read_ended_downloads(&setup, cx);
    assert_eq!(ended[0]["state"], "failed");
    assert_eq!(ended[0]["problem"], "The connection was lost.");
    assert_ticked(
        &["a_started_download_is_heard", "a_failed_download_is_heard"],
        &setup,
        cx,
    );
}

#[gpui::test]
fn choose_files_for_a_website(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let files = [PathBuf::from("/a.txt"), PathBuf::from("/b.txt")];
    for chosen in [Some(files.to_vec()), None] {
        let (answer, given) = wait_for_answer();
        let asks = Asks::ChooseFiles {
            can_be_several: true,
            can_be_folders: false,
            answer,
        };
        ask(&setup, "example.com", asks, cx);
        assert!(cx.did_prompt_for_paths());
        cx.simulate_path_prompt_response(|options| {
            assert!(options.files && options.multiple && !options.directories);
            chosen.clone()
        });
        cx.run_until_parked();
        assert_eq!(*given.borrow(), [chosen.unwrap_or_default()]);
    }
}

#[gpui::test]
fn a_website_shows_a_message(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    // A page that a mod wrote has no address to name.
    for (site, title) in [("example.com", "example.com says"), ("", "This page says")] {
        let (answer, given) = wait_for_answer();
        let message = "This is a message.".into();
        ask(&setup, site, Asks::ReadMessage { message, answer }, cx);
        assert_dialog(title, "This is a message.", cx);
        assert!(given.borrow().is_empty(), "the page didn't wait");
        press_in_dialog("OK", cx);
        assert_eq!(given.borrow().len(), 1);
    }
}

#[gpui::test]
fn a_website_asks_you_to_agree(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    // Both ask at once, and the second one waits for its turn.
    let ask_for = |message: &str, cx: &mut VisualTestContext| {
        let (answer, given) = wait_for_answer();
        let message = message.into();
        ask(&setup, "example.com", Asks::Agree { message, answer }, cx);
        given
    };
    let (first, second) = (ask_for("First?", cx), ask_for("Second?", cx));
    assert_dialog("example.com asks", "First?", cx);
    press_in_dialog("OK", cx);
    assert_eq!(*first.borrow(), [true]);
    assert!(second.borrow().is_empty());
    assert_dialog("example.com asks", "Second?", cx);
    press_in_dialog("Cancel", cx);
    assert_eq!(*second.borrow(), [false]);
    assert!(!cx.has_pending_prompt());
}

#[gpui::test]
fn a_website_asks_you_to_type_text(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let typed = [Some("Grace".to_string()), None];
    setup.typed_texts.borrow_mut().extend(typed.clone());
    for expected in typed {
        let (answer, given) = wait_for_answer();
        let asks = Asks::TypeText {
            message: "What is your name?".into(),
            default_text: "Ada".into(),
            answer,
        };
        ask(&setup, "example.com", asks, cx);
        assert_eq!(*given.borrow(), [expected]);
    }
    let dialog = TextDialog {
        title: "example.com asks".into(),
        message: "What is your name?".into(),
        default_text: "Ada".into(),
    };
    assert_eq!(*setup.text_dialogs.borrow(), [dialog.clone(), dialog]);
    assert!(!cx.has_pending_prompt());
}

/// Which crash is new is tested in src/logging.rs.
#[gpui::test]
fn a_crash_is_reported_at_the_next_start(cx: &mut TestAppContext) {
    let mut first = cx.new_app();
    let (setup, _) = open_test_config(&mut first);
    let notice = "Describe quit unexpectedly last time. The report is in /a/crash-1.txt.";
    setup.folder.write(NOTICE_ABOUT_LAST_RUN, notice);
    let (setup, cx) = open_again(setup, cx);
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 0, "{text}");
    assert!(text.contains(notice), "{text}");
}

#[gpui::test]
fn a_website_asks_for_camera_and_microphone(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    for (devices, name, button, may) in [
        (Devices::Camera, "camera", "Don't Allow", false),
        (Devices::Microphone, "microphone", "Allow", true),
        (
            Devices::CameraAndMicrophone,
            "camera and microphone",
            "Allow",
            true,
        ),
    ] {
        let (answer, given) = wait_for_answer();
        ask(
            &setup,
            "meet.example",
            Asks::UseDevices { devices, answer },
            cx,
        );
        let title = format!("meet.example wants to use your {name}");
        assert_dialog(&title, "", cx);
        press_in_dialog(button, cx);
        assert_eq!(*given.borrow(), [may]);
    }
}

/// That WebKit allows it is tested in tests/site_mods_in_webkit.rs.
#[gpui::test]
fn a_page_fills_the_screen(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    press_open_test_page(&setup, cx);
    assert!(address_of_newest_tab(&setup).contains("requestFullscreen"));

    // That WebKit says so is only tried by hand, because it needs a click in the floating video.
    let video_tab = newest_tab(&setup);
    open_new_tabs(1, cx);
    assert_ne!(setup.find_shown_tab(cx), Some(video_tab));
    let returns = PageEvent::VideoReturnsFromPictureInPicture(video_tab);
    setup.web.send(returns, cx);
    assert_eq!(setup.find_shown_tab(cx), Some(video_tab));
}

#[gpui::test]
fn zoom_only_the_page(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    open_new_tabs(1, cx);
    let tabs = setup.web.open_tabs();
    let rows = cx.debug_bounds("panel vertical-tabs");
    let before = setup.web.calls(tabs[1]).len();
    press_keys("cmd-+ cmd-= cmd-- cmd-0", cx);
    assert_eq!(
        setup.web.calls(tabs[1])[before..],
        ["zoom 1.1", "zoom 1.25", "zoom 1.1", "zoom 1"]
    );
    assert_eq!(cx.debug_bounds("panel vertical-tabs"), rows);
    // It stops at the ends.
    let press_often = |key: &str, cx: &mut VisualTestContext| {
        press_keys(&[key; 20].join(" "), cx);
        setup.web.calls(tabs[1]).last().unwrap().clone()
    };
    assert_eq!(press_often("cmd-+", cx), "zoom 3");
    assert_eq!(press_often("cmd--", cx), "zoom 0.5");
    // The other tab never changed.
    let calls = setup.web.calls(tabs[0]);
    assert!(!calls.iter().any(|call| call.starts_with("zoom")));
}

/// WebKit does both by itself. A swipe is only heard of afterwards, and nobody asked for it.
#[gpui::test]
fn swipe_and_pinch_a_page(cx: &mut TestAppContext) {
    const BACK: f32 = 22.;
    const FORWARD: f32 = 54.;
    let (setup, cx) = open_test_config(cx);
    let tab = setup.web.open_tabs()[0];
    setup.web.set_url(tab, ORDINARY_LINK, cx);
    setup.web.set_ways_to_go(tab, (true, false), cx);
    let before = setup.web.calls(tab).len();
    // What WebKit says after a swipe to the right.
    let earlier = "https://example.com/?earlier";
    setup.web.set_url(tab, earlier, cx);
    setup.web.set_ways_to_go(tab, (false, true), cx);
    assert_eq!(setup.web.calls(tab).len(), before);
    for x in [BACK, FORWARD] {
        click_in("panel address-bar", x, 22., cx);
    }
    assert_eq!(setup.web.calls(tab)[before..], ["forward"]);
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

#[gpui::test]
fn only_what_changed_is_redrawn(cx: &mut TestAppContext) {
    const COUNTER: &str = "redraw-counter-panel info: The code of this panel ran ";
    let (setup, cx) = open_test_config(cx);
    let count_runs = |setup: &Setup| {
        let said = setup.take_problems();
        said.iter().filter(|said| said.starts_with(COUNTER)).count()
    };
    assert!(count_runs(&setup) > 0);
    let tab = setup.web.open_tabs()[0];
    // What WebKit says after Back and Forward.
    for (url, title, ways_to_go) in [
        ("https://example.com/first", "First", (false, true)),
        ("https://example.org/second", "Second", (true, false)),
        ("https://example.com/first", "First", (false, true)),
    ] {
        setup.web.set_url(tab, url, cx);
        setup.web.set_ways_to_go(tab, ways_to_go, cx);
        setup.web.set_title(tab, title, cx);
        // The icon beside the title in the list of tabs.
        let icon = cx.debug_bounds(match title {
            "First" => "letter of https://example.com/first",
            _ => "letter of https://example.org/second",
        });
        let tabs = bounds_of("panel vertical-tabs", cx);
        assert!(icon.is_some_and(|icon| tabs.contains(&icon.center())));
    }
    assert_eq!(count_runs(&setup), 0);
    // It isn't stuck: this changes how everything looks.
    click_in("panel theme-toggle-panel", DARK_BUTTON, 24., cx);
    assert!(count_runs(&setup) > 0);
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

#[gpui::test]
fn hide_and_show_the_list_of_tabs(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    stop_motion(cx);
    let tab = setup.find_shown_tab(cx).unwrap();
    let calls = setup.web.calls(tab).len();
    let (pages, list) = (bounds_of("pages", cx), bounds_of(TABS, cx));
    for _ in 0..3 {
        press_keys("cmd-s", cx);
        assert!(cx.debug_bounds(TABS).is_none());
        let wider = bounds_of("pages", cx);
        assert_eq!((wider.left(), wider.right()), (px(0.), pages.right()));
        press_keys("cmd-s", cx);
        assert_eq!(bounds_of("pages", cx), pages);
        assert_eq!(bounds_of(TABS, cx), list);
    }
    assert_eq!(setup.web.calls(tab).len(), calls);

    // Saving a mod doesn't bring it back, but saving the layout does what the file says.
    press_keys("cmd-s", cx);
    let file = "setup/configs/checklist/mods/page-text-panel/main.js";
    let code = setup.folder.read(file);
    setup.folder.write(file, &format!("{code}\n"));
    wait_until_saves_are_noticed(cx);
    assert!(cx.debug_bounds(TABS).is_none());
    change_layout(&setup, "\"size\": 420", "\"size\": 400");
    wait_until_saves_are_noticed(cx);
    assert_eq!(bounds_of(TABS, cx), list);
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

#[gpui::test]
fn a_hidden_list_of_tabs_slides_in_over_the_page(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    cx.update(|window, _| window.activate_window());
    let first = setup.find_shown_tab(cx).unwrap();
    setup.web.set_url(first, "https://example.com/first", cx);
    open_new_tabs(1, cx);
    let (pages, list) = (bounds_of("pages", cx), bounds_of(TABS, cx));
    let hover = |x: f32, cx: &mut VisualTestContext| {
        cx.simulate_mouse_move(point(px(x), px(400.)), None, Modifiers::default());
        cx.run_until_parked();
    };
    // Straight from the list to the edge.
    hover(100., cx);
    press_keys("cmd-s", cx);
    watch_for(200, cx);
    assert!(cx.debug_bounds(TABS).is_none());
    let alone = bounds_of("pages", cx);
    assert_eq!((alone.left(), alone.right()), (px(0.), pages.right()));

    hover(3., cx);
    for _ in 0..8 {
        watch_for(32, cx);
        assert_eq!(bounds_of("pages", cx), alone);
    }
    assert_eq!(bounds_of(TABS, cx), list);
    // Its rows work.
    let row = bounds_of("letter of https://example.com/first", cx).center();
    click(row, cx);
    assert_eq!(setup.find_shown_tab(cx), Some(first));
    watch_for(1000, cx);
    assert_eq!(bounds_of(TABS, cx), list);
    // So does the menu of a row, also where it reaches outside the panel.
    right_click(row, cx);
    hover(700., cx);
    watch_for(1000, cx);
    assert_eq!(bounds_of(TABS, cx), list);
    let reload = point(list.right() + px(30.), row.y + px(41.));
    click(reload, cx);
    assert_eq!(setup.web.calls(first).last().unwrap(), "reload");
    // The menu gives the keyboard back to the row, and that doesn't hold the panel.
    for closes_menu_with_escape in [false, true] {
        if closes_menu_with_escape {
            hover(3., cx);
            watch_for(224, cx);
            right_click(row, cx);
            watch_for(32, cx);
            hover(700., cx);
            watch_for(1000, cx);
            assert_eq!(bounds_of(TABS, cx), list);
            press_keys("escape", cx);
        }
        hover(700., cx);
        watch_for(256, cx);
        assert_eq!(bounds_of(TABS, cx), list);
        watch_for(256, cx);
        assert!(cx.debug_bounds(TABS).is_none());
    }
    hover(3., cx);
    watch_for(224, cx);

    hover(700., cx);
    watch_for(256, cx);
    assert_eq!(bounds_of(TABS, cx), list);
    watch_for(256, cx);
    assert!(cx.debug_bounds(TABS).is_none());

    // Cmd+S while it is there keeps it, and only now does the page make room.
    hover(3., cx);
    watch_for(224, cx);
    press_keys("cmd-s", cx);
    assert_eq!(bounds_of(TABS, cx), list);
    assert_eq!(bounds_of("pages", cx), pages);
    hover(700., cx);
    watch_for(1000, cx);
    assert_eq!(bounds_of(TABS, cx), list);
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

#[gpui::test]
fn a_context_menu_works_with_the_keyboard(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let tab = setup.web.open_tabs()[0];
    let row = point(px(60.), px(middle_of_row(0)));
    let choice = |number: f32| point(row.x, row.y + px(41. + 36. * number));
    let reloads = |setup: &Setup| {
        let calls = setup.web.calls(tab);
        calls.iter().filter(|call| *call == "reload").count()
    };
    let choose_with = |keys: &str, cx: &mut VisualTestContext| {
        right_click(row, cx);
        press_keys(keys, cx);
        wait_until_saves_are_noticed(cx);
    };
    // Nothing is lit up at first, so Enter does nothing, and the menu stays.
    choose_with("enter", cx);
    assert_eq!(reloads(&setup), 0);
    press_keys("down enter", cx);
    assert_eq!(reloads(&setup), 1);
    // It has closed, so it hears no more keys.
    press_keys("down enter", cx);
    assert_eq!(reloads(&setup), 1);
    // The choices are Reload, Duplicate, Pin and Close. From the last, it goes on at the first.
    for keys in ["down down up enter", "up down enter", "down up down enter"] {
        let before = reloads(&setup);
        choose_with(keys, cx);
        assert_eq!(reloads(&setup), before + 1, "{keys}");
    }
    assert_eq!(setup.web.open_tabs().len(), 1);

    // The keys go on from where the mouse is.
    right_click(row, cx);
    cx.simulate_mouse_move(choice(0.), None, Modifiers::default());
    press_keys("down enter", cx);
    wait_until_saves_are_noticed(cx);
    assert_eq!(setup.web.open_tabs().len(), 2);
    // Escape chooses nothing.
    choose_with("down escape", cx);
    press_keys("enter", cx);
    assert_eq!(reloads(&setup), 4);

    // A button opens one too.
    let shown = setup.find_shown_tab(cx).unwrap();
    let calls = setup.web.calls(shown).len();
    click_in("panel component-library-panel", 234., 24., cx);
    press_keys("down enter", cx);
    assert_eq!(setup.web.calls(shown)[calls..], ["reload"]);
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

/// Its menu has the same width below a row and below a tile.
#[gpui::test]
fn the_tabs_of_vertical_tabs_have_the_same_menu(cx: &mut TestAppContext) {
    let (setup, cx) = open_vertical_tabs(cx);
    let tab = setup.find_shown_tab(cx).unwrap();
    setup.web.set_url(tab, "https://example.com/first", cx);
    let icon = "letter of https://example.com/first";
    let choose_with = |keys: &str, cx: &mut VisualTestContext| {
        let on_tab = bounds_of(icon, cx).center();
        right_click(on_tab, cx);
        press_keys(keys, cx);
        wait_until_saves_are_noticed(cx);
    };
    // After Rename.
    choose_with("down down enter", cx);
    assert_eq!(setup.web.calls(tab).last().unwrap(), "reload");
    let in_row = bounds_of(icon, cx);
    // Pin, and then Reload in the menu of the tile, which has no Rename.
    choose_with("down down down down enter", cx);
    assert_ne!(bounds_of(icon, cx), in_row);
    let before = setup.web.calls(tab).len();
    let on_tile = bounds_of(icon, cx).center();
    right_click(on_tile, cx);
    let panel = bounds_of(TABS, cx);
    click(point(panel.center().x, on_tile.y + px(24. + 23.)), cx);
    assert_eq!(setup.web.calls(tab)[before..], ["reload"]);
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

#[gpui::test]
fn a_panel_at_the_edge_stays_while_it_has_something_open(cx: &mut TestAppContext) {
    const EDGE_PANEL: &str = "panel edge-panel";
    let (setup, cx) = open_test_config(cx);
    cx.update(|window, _| window.activate_window());
    let pages = bounds_of("pages", cx);
    let hover = |at: Point<Pixels>, cx: &mut VisualTestContext| {
        cx.simulate_mouse_move(at, None, Modifiers::default());
        cx.run_until_parked();
    };
    let on_page = pages.center();
    let peek = |cx: &mut VisualTestContext| {
        hover(on_page, cx);
        hover(point(on_page.x, pages.bottom() - px(2.)), cx);
        watch_for(224, cx);
        let panel = bounds_of(EDGE_PANEL, cx);
        assert_eq!(
            (panel.bottom(), panel.size.height),
            (pages.bottom(), px(64.))
        );
        panel
    };
    let goes_after_a_moment = |cx: &mut VisualTestContext| {
        watch_for(256, cx);
        assert_eq!(bounds_of(EDGE_PANEL, cx).bottom(), pages.bottom());
        watch_for(256, cx);
        assert!(cx.debug_bounds(EDGE_PANEL).is_none());
    };

    let panel = peek(cx);
    click(panel.origin + point(px(72.), px(32.)), cx);
    let the_box = bounds_of("floating panel", cx);
    assert_eq!(the_box.left(), pages.left() + px(12.));
    assert_eq!(the_box.bottom(), panel.top() - px(12.));
    hover(the_box.center(), cx);
    watch_for(1000, cx);
    assert_eq!(bounds_of(EDGE_PANEL, cx), panel);
    assert_eq!(bounds_of("floating panel", cx), the_box);
    hover(on_page, cx);
    click(on_page, cx);
    assert!(!is_floating_panel_open(cx));
    goes_after_a_moment(cx);

    let panel = peek(cx);
    hover(panel.origin + point(px(200.), px(32.)), cx);
    watch_for(700, cx);
    // Above the panel, and over the page.
    hover(panel.origin + point(px(200.), px(-40.)), cx);
    watch_for(2000, cx);
    assert_eq!(bounds_of(EDGE_PANEL, cx), panel);
    hover(on_page, cx);
    // The card waits before it closes, and then the panel does.
    watch_for(304, cx);
    goes_after_a_moment(cx);
    assert_eq!(bounds_of("pages", cx), pages);
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

#[gpui::test]
fn a_hidden_address_bar_comes_back_when_you_need_it(cx: &mut TestAppContext) {
    const ADDRESS_BAR: &str = "panel address-bar";
    let (setup, cx) = open_test_config(cx);
    stop_motion(cx);
    let tab = setup.find_shown_tab(cx).unwrap();
    let pages = bounds_of("pages", cx);
    // The second time, the field has the keyboard when the bar goes away.
    for address in ["first.example", "second.example"] {
        press_keys("cmd-l cmd-shift-b", cx);
        assert!(cx.debug_bounds(ADDRESS_BAR).is_none());
        assert_eq!(bounds_of("pages", cx).top(), bounds_of(TABS, cx).top());
        press_keys("cmd-l", cx);
        assert_eq!(bounds_of("pages", cx), pages);
        cx.simulate_input(address);
        press_keys("enter", cx);
        let calls = setup.web.calls(tab);
        assert_eq!(calls.last().unwrap(), &format!("load https://{address}"));
    }

    let is_typing =
        |cx: &mut VisualTestContext| cx.update(|window, _| is_text_field_focused(window));
    let field = bounds_of(ADDRESS_BAR, cx).center();
    click(field, cx);
    cx.simulate_input("unfinished");
    assert!(is_typing(cx));
    // Again in the field, so you go on typing.
    click(field, cx);
    assert!(is_typing(cx));
    let tabs = bounds_of(TABS, cx);
    click(point(tabs.center().x, tabs.bottom() - px(20.)), cx);
    assert!(!is_typing(cx));
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

/// In the blank part beside the buttons of the window.
const BLANK_PART: Point<Pixels> = point(px(160.), px(20.));

#[gpui::test]
fn drag_the_window_by_its_blank_parts(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    stop_motion(cx);
    // What begins elsewhere doesn't move the window. GPUI's window for tests would panic.
    let address = bounds_of("panel address-bar", cx).center();
    let tab = point(px(60.), px(middle_of_row(0)));
    for from in [address, tab, ON_PAGE] {
        drag_to(from, BLANK_PART, cx);
    }
    press_keys("cmd-s", cx);
    // In the corner now, where it leaves room for the buttons itself.
    assert_eq!(bounds_of("panel address-bar", cx).left(), px(0.));
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

#[gpui::test]
#[should_panic(expected = "not implemented")]
fn a_press_on_the_blank_part_moves_the_window(cx: &mut TestAppContext) {
    let (_setup, cx) = open_test_config(cx);
    drag_to(BLANK_PART, BLANK_PART + point(px(9.), px(9.)), cx);
}

/// What the guide for agents says about a panel that moves the window wherever it is blank.
fn open_panel_that_is_mostly_blank(cx: &mut TestAppContext) -> (Setup, &mut VisualTestContext) {
    let (setup, cx) = open_test_config(cx);
    let code = r#"import { View, div } from "gpui-kit";
import { v_flex } from "gpui-base";
import { renderWindowDragArea } from "core/component-library";
import { openTab } from "core/tabs";
import { ListRow } from "core/ui";
export default class extends View {
  render() {
    return v_flex().relative().size_full().pt(44).px(10)
      .child(renderWindowDragArea().absolute().top(0).left(0).size_full())
      .child(div().on_mouse_down("left", (event, cx) => cx.stop_propagation())
        .child(ListRow.new("row").label("Open").on_click(() => openTab("https://row.test/"))));
  }
}"#;
    setup.write_mod("vertical-tabs", code);
    wait_until_saves_are_noticed(cx);
    (setup, cx)
}

#[gpui::test]
fn a_row_before_a_drag_area_still_works(cx: &mut TestAppContext) {
    let (setup, cx) = open_panel_that_is_mostly_blank(cx);
    click_in(TABS, 60., 62., cx);
    assert_eq!(address_of_newest_tab(&setup), "load https://row.test/");
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

#[gpui::test]
#[should_panic(expected = "not implemented")]
fn the_margin_beside_that_row_moves_the_window(cx: &mut TestAppContext) {
    let (_setup, cx) = open_panel_that_is_mostly_blank(cx);
    click_in(TABS, 4., 62., cx);
}

const RUN_ACTIONS_PANEL: &str = "panel run-actions-panel";

#[gpui::test]
fn a_mod_runs_any_action(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    stop_motion(cx);
    let tab = setup.find_shown_tab(cx).unwrap();
    click_in(RUN_ACTIONS_PANEL, 155., 24., cx);
    assert!(is_floating_panel_open(cx));
    press_keys("escape", cx);
    assert!(!is_floating_panel_open(cx));
    click_in(RUN_ACTIONS_PANEL, 253., 24., cx);
    let calls = setup.web.calls(tab);
    assert!(calls.last().unwrap().starts_with("zoom"), "{calls:?}");
    press_keys("cmd-0", cx);
    click_in(RUN_ACTIONS_PANEL, 57., 24., cx);
    assert!(cx.debug_bounds(RUN_ACTIONS_PANEL).is_none());
    for _ in 0..2 {
        choose_menu_item("Mods", "Show the Action Buttons", cx);
        assert!(cx.debug_bounds(RUN_ACTIONS_PANEL).is_some());
    }
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

#[gpui::test]
fn a_mod_in_a_loop_is_stopped(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let tab = setup.find_shown_tab(cx).unwrap();
    click_in(RUN_ACTIONS_PANEL, 351., 24., cx);
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 1);
    let expected = "loop detected: run-actions-panel is behaving badly and keeps repeating calls";
    assert!(text.contains(expected), "{text}");
    wait_until_saves_are_noticed(cx);
    // Whatever the window says about it is above the buttons, so this is measured from below.
    let buttons = bounds_of(RUN_ACTIONS_PANEL, cx);
    click(
        point(buttons.left() + px(253.), buttons.bottom() - px(24.)),
        cx,
    );
    assert!(setup.web.calls(tab).last().unwrap().starts_with("zoom"));
}

/// Whether you are logged out needs a real website, and that what site mods keep stays needs
/// WebKit. That the panel waits for the engine is tested in tests_of_core_actions.rs.
#[gpui::test]
fn clear_cookies_and_site_data(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let website_data = setup.web.website_data.clone();
    const CLEAR: &str = "panel clear-website-data-panel";
    click_in(CLEAR, 57., 24., cx);
    assert_eq!(website_data.cleared(), [WebsiteData::Cookies]);
    website_data.finish(cx);
    click_in(CLEAR, 155., 24., cx);
    let both = [WebsiteData::Cookies, WebsiteData::Everything];
    assert_eq!(website_data.cleared(), both);
    website_data.finish(cx);
    // The pages stay.
    assert_eq!(setup.web.open_tabs().len(), 1);
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

#[gpui::test]
fn the_address_bar_keeps_its_height(cx: &mut TestAppContext) {
    const ADDRESS_BAR: &str = "panel address-bar";
    let (setup, cx) = open_test_config(cx);
    let (bar, pages) = (bounds_of(ADDRESS_BAR, cx), bounds_of("pages", cx));
    let line_below_bar = point(pages.center().x, pages.top());
    drag_to(line_below_bar, line_below_bar + point(px(0.), px(50.)), cx);
    assert_eq!(bounds_of(ADDRESS_BAR, cx), bar);
    assert_eq!(bounds_of("pages", cx), pages);

    // The line beside the list of tabs still moves.
    let line_beside_tabs = point(pages.left(), pages.center().y);
    drag_to(
        line_beside_tabs,
        line_beside_tabs + point(px(50.), px(0.)),
        cx,
    );
    assert_eq!(bounds_of("pages", cx).left(), pages.left() + px(50.));
    assert_eq!(bounds_of(ADDRESS_BAR, cx).size.height, bar.size.height);

    // Without the setting, the first line moves too.
    change_layout(&setup, ", \"resizable\": false", "");
    wait_until_saves_are_noticed(cx);
    drag_to(line_below_bar, line_below_bar + point(px(0.), px(50.)), cx);
    let height = bounds_of(ADDRESS_BAR, cx).size.height;
    assert_eq!(height, bar.size.height + px(50.));
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

#[gpui::test]
fn the_panes_follow_the_pointer(cx: &mut TestAppContext) {
    const TABS: &str = "panel vertical-tabs";
    let (setup, cx) = open_test_config(cx);
    let pages = bounds_of("pages", cx);
    let line = point(pages.left(), pages.center().y);
    let (none, left) = (Modifiers::default(), MouseButton::Left);
    cx.simulate_mouse_move(line, None, none);
    cx.simulate_mouse_down(line, left, none);
    // Over the page, then back a little.
    for by in [80., 50.] {
        cx.simulate_mouse_move(line + point(px(by), px(0.)), left, none);
        assert_eq!(bounds_of("pages", cx).left(), pages.left() + px(by));
        assert_eq!(bounds_of(TABS, cx).right(), pages.left() + px(by));
        assert_eq!(bounds_of("pages", cx).right(), pages.right());
    }
    cx.simulate_mouse_up(line + point(px(50.), px(0.)), left, none);
    cx.run_until_parked();
    assert_eq!(bounds_of("pages", cx).left(), pages.left() + px(50.));
    // Again to the left, and this time the browser never hears that the button came up.
    let line = line + point(px(50.), px(0.));
    cx.simulate_mouse_down(line, left, none);
    cx.simulate_mouse_move(line - point(px(30.), px(0.)), left, none);
    cx.simulate_mouse_move(line - point(px(90.), px(0.)), None, none);
    assert_eq!(bounds_of("pages", cx).left(), pages.left() + px(20.));
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

#[gpui::test]
fn double_click_a_line_to_put_back_its_size(cx: &mut TestAppContext) {
    const TABS: &str = "panel vertical-tabs";
    let (setup, cx) = open_test_config(cx);
    let (tabs, pages) = (bounds_of(TABS, cx), bounds_of("pages", cx));
    let line = point(pages.left(), pages.center().y);
    drag_to(line, line + point(px(70.), px(0.)), cx);
    assert_eq!(bounds_of(TABS, cx).size.width, tabs.size.width + px(70.));
    let moved_line = line + point(px(70.), px(0.));
    for click_count in [1, 2] {
        cx.simulate_event(gpui::MouseDownEvent {
            button: MouseButton::Left,
            position: moved_line,
            modifiers: Modifiers::default(),
            click_count,
            first_mouse: false,
        });
        cx.simulate_mouse_up(moved_line, MouseButton::Left, Modifiers::default());
    }
    cx.run_until_parked();
    assert_eq!(bounds_of(TABS, cx), tabs);
    assert_eq!(bounds_of("pages", cx), pages);
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

/// Returns what was in the file before.
fn change_layout(setup: &Setup, from: &str, to: &str) -> String {
    let before = setup.folder.read("setup/configs/checklist/layout.json");
    assert_eq!(before.matches(from).count(), 1, "{from}");
    let after = before.replace(from, to);
    setup
        .folder
        .write("setup/configs/checklist/layout.json", &after);
    before
}

#[gpui::test]
fn add_a_menu_item_of_your_own(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let item = r#"{ "title": "Bring It Back", "action": "history.reopenLastClosedTab" },"#;
    change_layout(&setup, "\"tabs\": [", &format!("\"tabs\": [{item}"));
    wait_until_saves_are_noticed(cx);
    open_new_tabs(1, cx);
    press_keys("cmd-w", cx);
    assert_eq!(setup.web.open_tabs().len(), 1);
    choose_menu_item("Tabs", "Bring It Back", cx);
    assert_eq!(setup.web.open_tabs().len(), 2);
    choose_menu_item("Tabs", "Open example.com", cx);
    assert_eq!(address_of_newest_tab(&setup), "load https://example.com");
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

#[gpui::test]
fn a_wrong_menu_item_is_explained(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    assert!(can_choose("Tabs", "Reopen Closed Tab", cx));
    let before = change_layout(&setup, "reopenLastClosedTab", "reopenLastTab");
    wait_until_saves_are_noticed(cx);
    assert!(!can_choose("Tabs", "Reopen Closed Tab", cx));
    assert!(can_choose("Tabs", "New Tab", cx));
    assert!(can_choose("Mods", "Restart in Safe Mode", cx));
    assert!(cx.debug_bounds("menu-problems").is_some());
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 1);
    for expected in [
        "Broken menu item \"Reopen Closed Tab\" in ",
        "layout.json: the mod \"history\" has no action",
    ] {
        assert!(text.contains(expected), "{expected}: {text}");
    }
    setup
        .folder
        .write("setup/configs/checklist/layout.json", &before);
    wait_until_saves_are_noticed(cx);
    assert!(can_choose("Tabs", "Reopen Closed Tab", cx));
    assert!(cx.debug_bounds("menu-problems").is_none());
}

const SHOW_THEME_SWITCH: &str = "Show the Theme Switch…";
const SHOW_SEARCH_BOX: &str = "Show the Search Box…";

#[gpui::test]
fn open_a_box_over_the_page(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let ways_to_close: [fn(&mut VisualTestContext); 3] = [
        |cx| press_keys("escape", cx),
        |cx| click(bounds_of("close floating panel", cx).center(), cx),
        |cx| click(bounds_of("pages", cx).origin + point(px(20.), px(20.)), cx),
    ];
    for close in ways_to_close {
        choose_menu_item("Mods", SHOW_THEME_SWITCH, cx);
        assert!(is_floating_panel_open(cx));
        assert!(cx.debug_bounds("panel theme-toggle-panel").is_some());
        close(cx);
        assert!(!is_floating_panel_open(cx));
    }
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 0, "{text}");
}

#[gpui::test]
fn type_in_a_floating_panel(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    for address in ["first.example", "second.example"] {
        let before = setup.web.open_tabs().len();
        choose_menu_item("Mods", SHOW_SEARCH_BOX, cx);
        cx.simulate_input(address);
        press_keys("enter", cx);
        assert!(!is_floating_panel_open(cx));
        assert_eq!(setup.web.open_tabs().len(), before + 1);
        // Only what was typed now, so it was empty.
        let loaded = address_of_newest_tab(&setup);
        assert_eq!(loaded, format!("load https://{address}"));
        assert_eq!(setup.find_shown_tab(cx), Some(newest_tab(&setup)));
    }
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

#[gpui::test]
fn search_or_open_an_address_in_a_new_tab(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    for (typed, expected) in [
        ("example.com", "load https://example.com"),
        (
            "tallest mountain",
            "load https://duckduckgo.com/?q=tallest%20mountain",
        ),
    ] {
        let before = setup.web.open_tabs().len();
        press_keys("cmd-t", cx);
        assert!(cx.debug_bounds("panel floating search-box").is_some());
        cx.simulate_input(typed);
        press_keys("enter", cx);
        assert!(!is_floating_panel_open(cx));
        assert_eq!(setup.web.open_tabs().len(), before + 1);
        assert_eq!(address_of_newest_tab(&setup), expected);
        assert_eq!(setup.find_shown_tab(cx), Some(newest_tab(&setup)));
    }
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

#[gpui::test]
fn pages_visited_most_come_first(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let tab = setup.web.open_tabs()[0];
    let elsewhere = "https://elsewhere.test/";
    for url in [
        "https://example.com/",
        elsewhere,
        "https://example.com/",
        elsewhere,
        "https://example.com/",
        "https://example.org/",
        elsewhere,
    ] {
        setup.web.set_url(tab, url, cx);
        setup.web.reach(tab, url, cx);
    }
    // The first row is what was typed.
    choose_menu_item("Mods", SHOW_SEARCH_BOX, cx);
    cx.simulate_input("example");
    cx.run_until_parked();
    click_in("panel floating pretend-search-box", 60., 94., cx);
    assert_eq!(address_of_newest_tab(&setup), "load https://example.com/");
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

pub(super) const VISITED_PAGE: &str = "https://apple.example/visited";

/// The first tab has a page about apples, and had another one before. A newer tab is on screen.
pub(super) fn visit_two_pages_about_apples(setup: &Setup, cx: &mut VisualTestContext) -> TabId {
    let tab = setup.web.open_tabs()[0];
    for url in [VISITED_PAGE, "https://apple.example/open"] {
        setup.web.set_url(tab, url, cx);
        setup.web.reach(tab, url, cx);
    }
    open_new_tabs(1, cx);
    assert_ne!(setup.find_shown_tab(cx), Some(tab));
    tab
}

#[gpui::test]
fn suggestions_in_a_box_with_another_look(cx: &mut TestAppContext) {
    const BOX: &str = "panel floating pretend-search-box";
    let (setup, cx) = open_test_config(cx);
    let tab = visit_two_pages_about_apples(&setup, cx);
    // The rows are below the field, and the first is what was typed.
    let click_row = |from_top: f32, cx: &mut VisualTestContext| {
        choose_menu_item("Mods", SHOW_SEARCH_BOX, cx);
        cx.simulate_input("apple");
        cx.run_until_parked();
        click_in(BOX, 60., from_top, cx);
        assert!(!is_floating_panel_open(cx));
    };
    const SECOND: f32 = 94.;
    const THIRD: f32 = 126.;
    click_row(SECOND, cx);
    assert_eq!(setup.find_shown_tab(cx), Some(tab));
    assert_eq!(setup.web.open_tabs().len(), 2);
    // Below the open tab is its page, to open again.
    open_new_tabs(1, cx);
    click_row(THIRD, cx);
    assert_eq!(setup.web.open_tabs().len(), 4);
    let loaded = address_of_newest_tab(&setup);
    assert_eq!(loaded, "load https://apple.example/open");
    // Once that page is on screen, it isn't offered.
    let newest = newest_tab(&setup);
    setup.web.set_url(newest, "https://apple.example/open", cx);
    click_row(SECOND, cx);
    assert_eq!(setup.web.open_tabs().len(), 5);
    let loaded = address_of_newest_tab(&setup);
    assert_eq!(loaded, format!("load {VISITED_PAGE}"));
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

const OPEN_COUNTER: &str = "Open the Counter in a Tab";
const COUNTER: &str = "mod://counter-page";
/// In the list of tabs, so that is how many there are.
const ICON_OF_COUNTER: &str = "letter of mod://counter-page";

fn press_count(cx: &mut VisualTestContext) {
    click_in("pages", 84., 88., cx);
}

/// What the counter says when you press “Count”.
fn count(setup: &Setup, cx: &mut VisualTestContext) -> String {
    setup.take_problems();
    press_count(cx);
    let said = setup.take_problems();
    let counted = said.last().and_then(|said| said.split_once("counted "));
    counted.unwrap().1.trim().to_string()
}

/// As mods see them. Do this last.
fn read_open_tabs(setup: &Setup, cx: &mut VisualTestContext) -> Vec<Value> {
    let code = test_mod("", "report(core.getOpenTabs());");
    setup.write_mod("vertical-tabs", &code);
    wait_until_saves_are_noticed(cx);
    setup.click_and_get_report(cx).as_array().unwrap().clone()
}

#[gpui::test]
fn open_a_mod_in_a_tab(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let page = setup.find_shown_tab(cx).unwrap();
    choose_menu_item("Mods", OPEN_COUNTER, cx);
    assert!(cx.debug_bounds(ICON_OF_COUNTER).is_some());
    // It made no page, and none is on screen.
    assert_eq!(setup.web.open_tabs(), [page]);
    assert_eq!(setup.find_shown_tab(cx), None);
    assert_eq!(count(&setup, cx), "1");

    click_in("pages", 232., 88., cx);
    assert_eq!(address_of_newest_tab(&setup), "load https://example.com/");
    assert_eq!(setup.find_shown_tab(cx), Some(newest_tab(&setup)));
    choose_menu_item("Mods", OPEN_COUNTER, cx);
    assert_eq!(setup.find_shown_tab(cx), None);
    assert_eq!(count(&setup, cx), "2");
    assert_eq!(setup.ask_for_problems(cx).1, 0);

    let tabs = read_open_tabs(&setup, cx);
    assert_eq!(tabs.len(), 3);
    assert_eq!(tabs[1]["title"], "Counter");
    assert_eq!(tabs[1]["url"], COUNTER);
    assert_eq!(tabs[1]["live"], "ready");
}

#[gpui::test]
fn a_mod_in_a_tab_keeps_its_state(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    choose_menu_item("Mods", OPEN_COUNTER, cx);
    for _ in 0..3 {
        press_count(cx);
    }
    click_in(TABS, 60., middle_of_row(0), cx);
    assert!(setup.find_shown_tab(cx).is_some());
    click_in(TABS, 60., middle_of_row(1), cx);
    assert_eq!(setup.find_shown_tab(cx), None);
    assert_eq!(count(&setup, cx), "4");
    for (from, to) in [
        ("\"size\": 420", "\"size\": 400"),
        ("\"size\": 400", "\"size\": 420"),
    ] {
        change_layout(&setup, from, to);
        wait_until_saves_are_noticed(cx);
    }
    assert_eq!(count(&setup, cx), "5");
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

#[gpui::test]
fn type_in_a_mod_in_a_tab(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let page = setup.find_shown_tab(cx).unwrap();
    click(bounds_of("pages", cx).center(), cx);
    choose_menu_item("Mods", OPEN_COUNTER, cx);
    click_in("pages", 120., 134., cx);
    cx.simulate_input("apples");
    assert_eq!(count(&setup, cx), "1 apples");
    press_keys("cmd-w", cx);
    assert!(cx.debug_bounds(ICON_OF_COUNTER).is_none());
    assert_eq!(setup.find_shown_tab(cx), Some(page));
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

#[gpui::test]
fn a_mod_in_a_tab_comes_back(cx: &mut TestAppContext) {
    let mut first = cx.new_app();
    let (setup, window) = open_test_config(&mut first);
    let page = setup.find_shown_tab(window).unwrap();
    choose_menu_item("Mods", OPEN_COUNTER, window);
    assert_eq!(count(&setup, window), "1");
    press_keys("cmd-w", window);
    assert_eq!(setup.find_shown_tab(window), Some(page));
    wait_until_saves_are_noticed(window);
    press_keys("cmd-shift-t", window);
    assert_eq!(setup.find_shown_tab(window), None);
    assert_eq!(count(&setup, window), "1");
    wait_until_saves_are_noticed(window);

    let (setup, cx) = open_again(setup, cx);
    assert!(cx.debug_bounds(ICON_OF_COUNTER).is_some());
    // The other tab hasn't loaded.
    assert!(setup.web.open_tabs().is_empty());
    assert_eq!(count(&setup, cx), "1");
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

#[gpui::test]
fn a_broken_mod_in_a_tab_says_why(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let file = "setup/configs/checklist/mods/counter-page/main.js";
    let code = setup.folder.read(file);
    setup.folder.write(file, &format!("oops({code}"));
    wait_until_saves_are_noticed(cx);
    assert_eq!(setup.ask_for_problems(cx).1, 0);
    choose_menu_item("Mods", OPEN_COUNTER, cx);
    let problem = bounds_of("mod-problems", cx);
    assert!(bounds_of("pages", cx).contains(&problem.center()));
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 1);
    assert!(text.contains(file), "{text}");
    setup.folder.write(file, &code);
    wait_until_saves_are_noticed(cx);
    assert!(cx.debug_bounds("mod-problems").is_none());
    assert_eq!(count(&setup, cx), "1");
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

/// What WebKit does with such a link is tested in tests/site_mods_in_webkit.rs.
#[gpui::test]
fn websites_can_not_open_a_mod(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let page = press_open_test_page(&setup, cx);
    let before = setup.web.open_tabs();
    press_link(&setup, page, COUNTER, cx);
    let last_call = setup.web.calls(page).pop().unwrap();
    assert_eq!(last_call, format!("refuse {COUNTER}"));
    let tab = TabId::new();
    let event = PageEvent::Opened {
        tab,
        opener: page,
        url: COUNTER.into(),
        page: setup.web.page(tab),
    };
    setup.web.send(event, cx);
    // Nor by saying that it is there already.
    setup.web.set_url(page, COUNTER, cx);
    assert_eq!(setup.web.open_tabs(), before);
    assert_eq!(setup.find_shown_tab(cx), Some(page));
    assert!(cx.debug_bounds(ICON_OF_COUNTER).is_none());
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

pub(super) const FIND_BOX: &str = "panel floating find-in-page";
const PAGE_TEXT_PANEL: &str = "panel page-text-panel";
const TEXT_OF_TEST_PAGE: &str = "A needle and a needle. Carrots are a vegetable. A needle in a \
    frame. The last needle. Spinach is a vegetable too.";

fn find(text: &str, cx: &mut VisualTestContext) {
    press_keys("cmd-f", cx);
    cx.simulate_input(text);
    wait_until_saves_are_noticed(cx);
}

fn open_page_with_text(setup: &Setup, cx: &mut VisualTestContext) -> TabId {
    let page = press_open_test_page(setup, cx);
    setup.web.set_text(page, TEXT_OF_TEST_PAGE);
    page
}

/// Where each needle of the test page is.
fn places_of_needles() -> Vec<usize> {
    let found = TEXT_OF_TEST_PAGE.match_indices("needle");
    found.map(|(place, _)| place).collect()
}

/// What is coloured, with the colour on top last: its name, and where each part begins.
fn read_colored(setup: &Setup, page: TabId) -> Vec<(String, Vec<usize>)> {
    let highlights = setup.web.highlights(page).into_iter();
    highlights
        .map(|highlight| {
            let places = highlight.ranges.iter().map(|range| range.start);
            (highlight.color.name, places.collect())
        })
        .collect()
}

/// All needles are coloured, and this one stands out.
fn assert_on_needle(place: usize, setup: &Setup, page: TabId) {
    let places = places_of_needles();
    let current = vec![places[place]];
    let expected = [
        ("highlight".to_string(), places),
        ("highlight_strong".to_string(), current),
    ];
    assert_eq!(read_colored(setup, page), expected);
}

#[gpui::test]
fn find_words_on_a_page(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let page = open_page_with_text(&setup, cx);
    press_keys("cmd-f", cx);
    let (pages, panel) = (bounds_of("pages", cx), bounds_of(FIND_BOX, cx));
    let distance = pages.top_right() - panel.top_right();
    assert_eq!(distance, point(px(12.), px(-12.)));
    // It waits until you stop typing, so it searches once.
    cx.simulate_input("needle");
    wait_until_saves_are_noticed(cx);
    let searches = setup.web.take_searches(page);
    assert_eq!(searches.len(), 1);
    assert_eq!(searches[0].text, "needle");
    assert_on_needle(0, &setup, page);
    let scrolled = setup.web.calls(page).pop().unwrap();
    assert_eq!(scrolled, "scroll to needle at 2");

    // Without any text, nothing is coloured at once.
    press_keys("cmd-a backspace", cx);
    assert!(read_colored(&setup, page).is_empty());
    // Enter doesn't wait.
    cx.simulate_input("vegetable");
    press_keys("enter", cx);
    assert_eq!(read_colored(&setup, page)[0].1.len(), 2);
    wait_until_saves_are_noticed(cx);
    assert_eq!(setup.web.take_searches(page).len(), 1);
    assert_eq!(read_colored(&setup, page)[0].1.len(), 2);
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 0, "{text}");
    assert!(!text.contains("find-in-page:"), "{text}");
}

#[gpui::test]
fn go_from_match_to_match(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let page = open_page_with_text(&setup, cx);
    find("needle", cx);
    assert_on_needle(0, &setup, page);
    for place in [1, 2, 3, 0, 1] {
        press_keys("enter", cx);
        assert_on_needle(place, &setup, page);
        let scrolled = setup.web.calls(page).pop().unwrap();
        let place = places_of_needles()[place];
        assert_eq!(scrolled, format!("scroll to needle at {place}"));
    }
    for place in [0, 3] {
        press_keys("shift-enter", cx);
        assert_on_needle(place, &setup, page);
    }
    // Also while the page has the keyboard.
    click(bounds_of(TABS, cx).origin + point(px(60.), px(600.)), cx);
    for (key, place) in [("cmd-g", 0), ("cmd-shift-g", 3), ("cmd-shift-g", 2)] {
        press_keys(key, cx);
        assert_on_needle(place, &setup, page);
    }
    // The page has changed, and what you were on is now somewhere else in the list.
    let (first, rest) = TEXT_OF_TEST_PAGE.split_once(' ').unwrap();
    let longer = format!("{first} needle {rest}");
    setup.web.set_text(page, &longer);
    press_keys("cmd-g", cx);
    let all = &read_colored(&setup, page)[0].1;
    assert_eq!(all.len(), 5);
    // Keys that come faster than the page answers all count.
    setup.web.set_text(page, TEXT_OF_TEST_PAGE);
    press_keys("cmd-f cmd-a", cx);
    cx.simulate_input("needle");
    press_keys("enter", cx);
    wait_until_saves_are_noticed(cx);
    cx.simulate_keystrokes("cmd-g cmd-g cmd-g");
    cx.run_until_parked();
    let last = read_colored(&setup, page).pop().unwrap();
    assert_eq!(last.1.len(), 1);
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

#[gpui::test]
fn the_find_box_follows_the_page(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let page = open_page_with_text(&setup, cx);
    let first = setup.web.open_tabs()[0];
    setup.web.set_text(first, "One needle.");
    find("needle", cx);
    click_in(TABS, 60., middle_of_row(0), cx);
    wait_until_saves_are_noticed(cx);
    assert_eq!(setup.find_shown_tab(cx), Some(first));
    assert!(cx.debug_bounds(FIND_BOX).is_some());
    assert!(read_colored(&setup, page).is_empty());
    assert_eq!(read_colored(&setup, first)[0].1, [4]);
    // You didn't ask for it now, so the page doesn't move.
    assert!(
        !setup
            .web
            .calls(first)
            .iter()
            .any(|call| call.contains("scroll"))
    );
    // Another address in the same tab.
    setup.web.set_text(first, "needle, needle");
    setup.web.set_url(first, "https://example.com/next", cx);
    wait_until_saves_are_noticed(cx);
    assert_eq!(read_colored(&setup, first)[0].1, [0, 8]);
    // The colours go with the box.
    let close = bounds_of(FIND_BOX, cx).top_right() + point(px(-20.), px(20.));
    click(close, cx);
    assert!(cx.debug_bounds(FIND_BOX).is_none());
    assert!(read_colored(&setup, first).is_empty());
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

#[gpui::test]
fn use_the_page_beside_the_find_box(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let page = open_page_with_text(&setup, cx);
    find("needle", cx);
    let panel = bounds_of(FIND_BOX, cx);
    click(panel.origin + point(px(-5.), px(5.)), cx);
    press_link(&setup, page, ORDINARY_LINK, cx);
    let last_call = setup.web.calls(page).pop().unwrap();
    assert_eq!(last_call, format!("follow {ORDINARY_LINK}"));
    assert_eq!(bounds_of(FIND_BOX, cx), panel);
    // With the keyboard in a page, Escape is for the page. Only a real page takes it when you
    // click there, and here another tab does.
    click_in(TABS, 60., middle_of_row(0), cx);
    press_keys("escape", cx);
    assert!(cx.debug_bounds(FIND_BOX).is_some());
    press_keys("cmd-f escape", cx);
    assert!(cx.debug_bounds(FIND_BOX).is_none());
}

#[gpui::test]
fn the_next_match_needs_the_find_box(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    press_keys("cmd-f escape", cx);
    setup.take_problems();
    press_keys("cmd-g", cx);
    let message = "cmd-g was pressed, but \"find-in-page\" isn't on screen, so nothing happened";
    assert_eq!(setup.take_problems(), [message]);
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 0);
    assert!(text.contains(message), "{text}");
    assert!(cx.debug_bounds("shortcut-problems").is_none());
}

const COLOR_A_WORD: f32 = 60.;
const SCROLL_TO_IT: f32 = 190.;
const REMOVE_COLOR: f32 = 320.;

#[gpui::test]
fn color_a_part_of_the_text(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let page = open_page_with_text(&setup, cx);
    let last = TEXT_OF_TEST_PAGE.rfind("vegetable").unwrap();
    click_in(PAGE_TEXT_PANEL, COLOR_A_WORD, 24., cx);
    let expected = [("selection".to_string(), vec![last])];
    assert_eq!(read_colored(&setup, page), expected);
    // The find box has colours of its own, also when it closes.
    find("needle", cx);
    assert_eq!(read_colored(&setup, page).len(), 3);
    press_keys("escape", cx);
    assert_eq!(read_colored(&setup, page), expected);
    // They follow the theme.
    let before = setup.web.highlights(page)[0].color.clone();
    click_in("panel theme-toggle-panel", DARK_BUTTON, 24., cx);
    let after = setup.web.highlights(page)[0].color.clone();
    assert_ne!(before.background, after.background);
    assert_eq!((&*before.text, &*after.text), ("#000000", "#ffffff"));
    click_in(PAGE_TEXT_PANEL, REMOVE_COLOR, 24., cx);
    assert!(read_colored(&setup, page).is_empty());

    // A view that starts again has coloured nothing.
    click_in(PAGE_TEXT_PANEL, COLOR_A_WORD, 24., cx);
    assert_eq!(read_colored(&setup, page).len(), 1);
    let file = "setup/configs/checklist/mods/page-text-panel/main.js";
    let code = setup.folder.read(file);
    setup.folder.write(file, &format!("{code}\n"));
    wait_until_saves_are_noticed(cx);
    assert!(read_colored(&setup, page).is_empty());
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

#[gpui::test]
fn scroll_to_a_part_of_the_text(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let page = open_page_with_text(&setup, cx);
    let last = TEXT_OF_TEST_PAGE.rfind("vegetable").unwrap();
    click_in(PAGE_TEXT_PANEL, SCROLL_TO_IT, 24., cx);
    let scrolled = setup.web.calls(page).pop().unwrap();
    assert_eq!(scrolled, format!("scroll to vegetable at {last}"));
    assert!(read_colored(&setup, page).is_empty());
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

#[gpui::test]
fn a_frameless_box_grows_with_the_font(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    // Both are as high as what is in them, so nothing is cut off.
    let sizes = |cx: &mut VisualTestContext| {
        press_keys("cmd-f", cx);
        let find_box = bounds_of(FIND_BOX, cx).size;
        press_keys("cmd-t", cx);
        let search_box = bounds_of("panel floating search-box", cx).size;
        press_keys("escape", cx);
        [find_box, search_box]
    };
    let before = sizes(cx);
    let theme = fs::read_to_string("themes/default-light.json").unwrap();
    let larger = theme.replacen('{', r#"{ "font": { "size": 18 },"#, 1);
    setup
        .folder
        .write("setup/configs/checklist/themes/default-light.json", &larger);
    wait_until_saves_are_noticed(cx);
    for (before, after) in before.iter().zip(sizes(cx)) {
        assert!(after.width > before.width * 1.2, "{before:?} {after:?}");
        assert!(after.height >= before.height, "{before:?} {after:?}");
    }
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

#[gpui::test]
fn the_floating_header_fits_the_theme(cx: &mut TestAppContext) {
    let (_setup, cx) = open_test_config(cx);
    choose_menu_item("Mods", SHOW_THEME_SWITCH, cx);
    let button = bounds_of("close floating panel", cx);
    assert_eq!((button.size.width, button.size.height), (px(36.), px(36.)));
    let seen = |cx: &mut VisualTestContext| {
        // Away from the button, so that the mouse doesn't colour it.
        cx.simulate_mouse_move(point(px(400.), px(400.)), None, Modifiers::default());
        cx.run_until_parked();
        [
            color_at("floating panel", 150., 10., cx),
            color_at("panel floating theme-toggle-panel", 260., 48., cx),
        ]
    };
    let light = seen(cx);
    click_in("panel floating theme-toggle-panel", DARK_BUTTON, 24., cx);
    let dark = seen(cx);
    for (dark, light) in dark.iter().zip(light) {
        assert!(dark.l < 0.35 && light.l > 0.7, "{dark:?} {light:?}");
    }
    click_in("panel floating theme-toggle-panel", SYSTEM_BUTTON, 24., cx);
    assert_eq!(seen(cx), light);
}

#[gpui::test]
fn a_broken_floating_panel_can_be_closed(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let file = "setup/configs/checklist/mods/pretend-search-box/main.js";
    let code = setup.folder.read(file);
    setup.folder.write(file, &format!("oops({code}"));
    wait_until_saves_are_noticed(cx);
    // Before anyone opens it.
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 1);
    assert!(text.contains(file), "{text}");
    for _ in 0..2 {
        choose_menu_item("Mods", SHOW_SEARCH_BOX, cx);
        let problem = bounds_of("mod-problems", cx);
        assert!(bounds_of("floating panel", cx).contains(&problem.center()));
        click(bounds_of("close floating panel", cx).center(), cx);
        assert!(!is_floating_panel_open(cx));
    }
    setup.folder.write(file, &code);
    wait_until_saves_are_noticed(cx);
    assert_eq!(setup.ask_for_problems(cx).1, 0);
    choose_menu_item("Mods", SHOW_SEARCH_BOX, cx);
    assert!(cx.debug_bounds("mod-problems").is_none());
    cx.simulate_input("works.example");
    press_keys("enter", cx);
    assert_eq!(address_of_newest_tab(&setup), "load https://works.example");
}

#[gpui::test]
fn turn_a_mod_off_and_on(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let mods = ["address-bar", "history", "hide-text"]
        .map(|mod_id| format!("setup/configs/checklist/mods/{mod_id}/mod.json"));
    let when_on = mods.clone().map(|file| setup.folder.read(&file));
    let tab = setup.web.open_tabs()[0];
    let pages_before = bounds_of("pages", cx);
    assert!(cx.debug_bounds("panel address-bar").is_some());
    let is_running = |mod_id: &str| setup.web.site_mods.running.borrow().contains_key(mod_id);
    assert!(is_running("hide-text"));

    for (file, on) in mods.iter().zip(&when_on) {
        let off = on.replacen('{', "{ \"enabled\": false,", 1);
        setup.folder.write(file, &off);
    }
    wait_until_saves_are_noticed(cx);
    assert!(cx.debug_bounds("panel address-bar").is_none());
    assert!(bounds_of("pages", cx).size.height > pages_before.size.height);
    assert!(!is_running("hide-text"));
    // Shortcuts and menu items for it aren't mistakes.
    press_keys("cmd-l cmd-shift-t", cx);
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 0, "{text}");
    let running = text.split("Running now:").nth(1).unwrap();
    for mod_id in ["address-bar", "history", "hide-text"] {
        let is_there = running
            .lines()
            .any(|it| it.starts_with(&format!("  {mod_id}")));
        assert!(!is_there, "{mod_id} in {text}");
    }
    assert!(find_in_menu("Tabs", "Reopen Closed Tab", cx).is_none());

    for (file, on) in mods.iter().zip(&when_on) {
        setup.folder.write(file, on);
    }
    wait_until_saves_are_noticed(cx);
    assert_eq!(bounds_of("pages", cx), pages_before);
    assert!(is_running("hide-text"));
    press_keys("cmd-l", cx);
    cx.simulate_input("typed.example");
    press_keys("enter", cx);
    assert_eq!(
        setup.web.calls(tab).last().unwrap(),
        "load https://typed.example"
    );
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

#[gpui::test]
fn the_list_of_mods_follows_your_files(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let tabs = setup.web.open_tabs();
    choose_menu_item("Mods", "Show All Mods…", cx);
    // A window of its own, so no mod can draw in it or cover it.
    assert!(!is_floating_panel_open(cx));
    let read = |cx: &mut VisualTestContext| cx.update(|_, cx| read_open_mod_list(cx)).unwrap();
    let find = |title: &str, cx: &mut VisualTestContext| {
        let mods = read(cx).into_iter();
        let mut found = mods.filter(|(it, _)| it == title);
        found.next().map(|(_, what_it_can_do)| what_it_can_do)
    };
    // Every mod of the config.
    let folders = fs::read_dir(setup.folder.path().join("setup/configs/checklist/mods"));
    assert_eq!(read(cx).len(), folders.unwrap().count());
    for (title, what_it_can_do) in [
        ("Hide the text", "Can read and change example.com"),
        ("Fetch", "Can send and receive data from example.com"),
        (
            "Images from websites",
            "Can show images from avatars.githubusercontent.com",
        ),
        ("Secret", "Can keep secrets in your Keychain"),
        ("Find in page", "Can read the text of open pages"),
        ("Tab opener", "Can open any web page"),
        ("Pretend ad blocker", "Can block what every website loads"),
        ("Run a test command", "Can run /bin/echo on this Mac, after asking you"),
    ] {
        let found = find(title, cx).unwrap_or_else(|| panic!("no {title} in {:?}", read(cx)));
        assert!(
            found.iter().any(|it| it == what_it_can_do),
            "{title}: {found:?}"
        );
    }

    let folder = "setup/configs/checklist/mods/fetch-panel";
    let file = &format!("{folder}/mod.json");
    let before = setup.folder.read(file);
    let change = |from: &str, to: &str, cx: &mut VisualTestContext| {
        assert!(before.contains(from));
        setup.folder.write(file, &before.replacen(from, to, 1));
        wait_until_saves_are_noticed(cx);
    };
    change("Fetch", "Another title", cx);
    assert!(find("Another title", cx).is_some());
    let more = r#""permissions": ["tabs:open-any-page"], "websites"#;
    change(r#""websites"#, more, cx);
    let both = [
        "Can open any web page",
        "Can send and receive data from example.com",
    ];
    assert_eq!(find("Fetch", cx).unwrap(), both);
    // One that is turned off isn't listed.
    change("{", r#"{ "enabled": false,"#, cx);
    assert_eq!(find("Fetch", cx), None);
    change("{", "{", cx);
    let folder = setup.folder.path().join(folder);
    let elsewhere = setup.folder.path().join("elsewhere");
    fs::rename(&folder, &elsewhere).unwrap();
    wait_until_saves_are_noticed(cx);
    assert_eq!(find("Fetch", cx), None);
    fs::rename(&elsewhere, &folder).unwrap();
    wait_until_saves_are_noticed(cx);
    assert!(find("Fetch", cx).is_some());

    // The menu brings the open one to the front instead of opening another.
    let count_windows = |cx: &mut VisualTestContext| cx.update(|_, cx| cx.windows().len());
    assert_eq!(count_windows(cx), 2);
    choose_menu_item("Mods", "Show All Mods…", cx);
    assert_eq!(count_windows(cx), 2);
    // Shortcuts are about the pages, so in the list they do nothing, but Cmd+W closes it.
    press_keys_in_mod_list("cmd-t", cx);
    assert_eq!(count_windows(cx), 2);
    press_keys_in_mod_list("cmd-w", cx);
    assert_eq!(count_windows(cx), 1);
    assert_eq!(setup.web.open_tabs(), tabs);
    choose_menu_item("Mods", "Show All Mods…", cx);
    press_keys_in_mod_list("escape", cx);
    assert_eq!(count_windows(cx), 1);
    assert_eq!(setup.ask_for_problems(cx).1, 0);
    // It goes with the browser, which would stay open without a window otherwise.
    choose_menu_item("Mods", "Show All Mods…", cx);
    cx.update(|window, _| window.remove_window());
    cx.run_until_parked();
    assert!(cx.cx.windows().is_empty());
}

/// As when that window is in front.
fn press_keys_in_mod_list(keys: &str, cx: &mut VisualTestContext) {
    let list = cx.update(|window, cx| {
        let others = |it: &AnyWindowHandle| it.window_id() != window.window_handle().window_id();
        cx.windows().into_iter().find(others).unwrap()
    });
    VisualTestContext::from_window(list, cx).simulate_keystrokes(keys);
    cx.run_until_parked();
}

/// That an answer arrives needs a website, so `tests/site_mods_in_webkit.rs` tries that with one
/// on this Mac.
#[gpui::test]
fn fetch_only_from_websites_the_mod_names(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    setup.take_problems();
    click_in("panel fetch-panel", 155., 24., cx);
    let problems = setup.take_problems().join("\n");
    let expected = r#"fetch() of https://example.org/ needs "https://example.org/" in "websitesThisModMayFetchFrom" of this mod's mod.json"#;
    assert!(problems.contains(expected), "{problems}");
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

/// The website is a pretend one. That the real downloader follows its rules is tried in
/// `src/site_icons/download_icon.rs`, with a website on this Mac.
#[gpui::test]
fn a_mod_shows_images_only_from_websites_it_names(cx: &mut TestAppContext) {
    const ADDRESS: &str = "https://avatars.githubusercontent.com/u/9919?s=128";
    const IMAGE: &str = "image https://avatars.githubusercontent.com/u/9919?s=128";
    const GRAY_BOX: &str = "gray box of image https://avatars.githubusercontent.com/u/9919?s=128";
    const NOT_LISTED: &str = "gray box of image https://example.org/image.png";
    const PANEL: &str = "panel website-images-panel";
    let (setup, cx) = open_test_config(cx);
    setup.web.icons.take_asked();
    click_in(PANEL, 60., 24., cx);
    assert_eq!(setup.web.icons.take_asked(), [ADDRESS]);
    let gray_box = bounds_of(GRAY_BOX, cx);
    assert_eq!(gray_box.size, size(px(36.), px(36.)));
    setup.web.icons.answer(ADDRESS, Ok(make_icon_file([255, 0, 0])));
    cx.run_until_parked();
    assert!(cx.debug_bounds(GRAY_BOX).is_none());
    assert_eq!(bounds_of(IMAGE, cx), gray_box);
    assert_eq!(setup.ask_for_problems(cx).1, 0);

    click_in(PANEL, 168., 24., cx);
    assert!(cx.debug_bounds(NOT_LISTED).is_some());
    let (text, exit_code) = setup.ask_for_problems(cx);
    let expected = r#"an image from https://example.org needs "https://example.org/" in "websitesThisModMayShowImagesFrom" of this mod's mod.json"#;
    assert!(exit_code == 1 && text.contains(expected), "{text}");

    // The message above the panel moved the buttons.
    let button = bounds_of(NOT_LISTED, cx).center() - point(px(190.), px(0.));
    click(button, cx);
    assert!(cx.debug_bounds(IMAGE).is_some());
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 0, "{text}");
    assert!(setup.web.icons.take_asked().is_empty());
}

#[gpui::test]
fn a_mod_keeps_a_secret(cx: &mut TestAppContext) {
    const TYPED: &str = "hunter2";
    let (setup, cx) = open_test_config(cx);
    let take_said = |cx: &mut VisualTestContext| {
        wait_until_saves_are_noticed(cx);
        setup.take_problems().join("\n")
    };
    let mut everything_said = take_said(cx);
    assert!(everything_said.contains("secret: None saved"), "{everything_said}");
    let copy = |cx: &mut VisualTestContext| {
        cx.write_to_clipboard(gpui::ClipboardItem::new_string("nothing".into()));
        press_keys("cmd-a", cx);
        press_keys("cmd-c", cx);
        cx.update(|_, cx| cx.read_from_clipboard().unwrap().text().unwrap())
    };
    // A field that hides nothing is copied.
    click_in("panel address-bar", 300., 22., cx);
    cx.simulate_input("shown");
    assert_eq!(copy(cx), "shown");
    click_in("panel secret-panel", 60., 24., cx);
    cx.simulate_input(TYPED);
    assert_eq!(copy(cx), "nothing");
    click_in("panel secret-panel", 210., 24., cx);
    let said = take_said(cx);
    assert!(said.contains("secret: Saved"), "{said}");
    everything_said += &said;
    let kept = setup.secrets_of_mods.list_secrets_of_fake();
    let [(name, secret)] = &kept[..] else {
        panic!("{} secrets", kept.len());
    };
    assert_eq!(name.mod_id, "secret-panel");
    assert_eq!(secret, TYPED);
    // The field is empty now, so this saves nothing.
    click_in("panel secret-panel", 210., 24., cx);
    let (report, problems) = setup.ask_for_problems(cx);
    assert_eq!(problems, 0);
    click_in("panel secret-panel", 280., 24., cx);
    let said = take_said(cx);
    assert!(said.contains("secret: None saved"), "{said}");
    assert!(setup.secrets_of_mods.list_secrets_of_fake().is_empty());
    everything_said += &said;
    everything_said += &report;
    assert!(!everything_said.contains(TYPED), "{everything_said}");
}

/// Whether an agent follows it can't be tried here.
#[gpui::test]
fn an_agent_finds_the_guide(cx: &mut TestAppContext) {
    let (setup, _) = open_test_config(cx);
    assert!(
        setup
            .folder
            .read("setup/CLAUDE.md")
            .starts_with("@AGENTS.md\n")
    );
    let index = setup.folder.read("setup/AGENTS.md");
    assert!(index.contains("`SKILL.md`"));
    // Everything it points to is there, and everything there is in it.
    let folder = setup.folder.path().join("setup");
    let in_code = index.split('`').skip(1).step_by(2);
    let paths: Vec<_> = in_code.filter(|it| it.starts_with("reference/")).collect();
    for path in &paths {
        let path = path
            .replace("core-<module>", "core-tabs")
            .replace("<name>", "history");
        assert!(folder.join(&path).exists(), "{path}");
    }
    for entry in fs::read_dir(folder.join("reference")).unwrap() {
        let entry = entry.unwrap();
        if entry.path().is_file() {
            continue; // Notes about the folder itself.
        }
        let name = entry.file_name().into_string().unwrap();
        let start = format!("reference/{name}/");
        let is_listed = paths.iter().any(|path| path.starts_with(&start));
        assert!(is_listed, "{name}");
    }
    let changes = setup.folder.read("setup/reference/CHANGELOG.md");
    assert!(changes.contains("\n### Breaking changes\n"));
    for shipped in fs::read_dir(folder.join("reference/app-mods")).unwrap() {
        let name = shipped.unwrap().file_name().into_string().unwrap();
        assert!(index.contains(&format!("\n- `{name}`: ")), "{name}");
    }
    let guide = setup.folder.read("setup/SKILL.md");
    assert!(guide.contains("shortcuts.json"));
}

#[gpui::test]
fn a_new_user_gets_a_config_of_their_own(cx: &mut TestAppContext) {
    const VERTICAL: [&str; 3] = [
        "vertical-tabs",
        "template vertical-tabs",
        "panel vertical-tabs",
    ];
    const HORIZONTAL: [&str; 3] = [
        "horizontal-tabs",
        "template horizontal-tabs",
        "panel horizontal-tabs",
    ];
    for ([template, card, panel], [_, other_card, other_panel]) in
        [(HORIZONTAL, VERTICAL), (VERTICAL, HORIZONTAL)]
    {
        let mut cx = cx.new_app();
        let folder = TemporaryFolder::new();
        folder.write(NEW_USER, "");
        let (setup, cx) = open_in(folder, &mut cx);
        // No browser yet, and nothing is written before you choose.
        assert!(cx.debug_bounds("pages").is_none());
        assert_eq!(read_menus(cx).len(), 1);
        let (text, exit_code) = setup.ask_for_problems(cx);
        assert_eq!(exit_code, 2, "{text}");
        assert!(text.contains("asking how to start"), "{text}");
        let folder = setup.folder.path().join("setup");
        assert!(!folder.join("configs").exists() && !folder.join("settings.json").exists());

        // Only the menu has the template windows-98.
        assert!(cx.debug_bounds("template windows-98").is_none());

        // Two quick clicks are one choice.
        let left = bounds_of("template vertical-tabs", cx);
        let right = bounds_of("template horizontal-tabs", cx);
        assert!(left.right() < right.left() && left.top() == right.top());
        let at = bounds_of(card, cx).center();
        cx.simulate_click(at, Modifiers::default());
        cx.simulate_click(at, Modifiers::default());
        cx.run_until_parked();
        assert!(cx.debug_bounds(card).is_none() && cx.debug_bounds(other_card).is_none());
        let (text, exit_code) = setup.ask_for_problems(cx);
        assert_eq!(exit_code, 0, "{text}");
        assert!(
            text.starts_with("Config in use: My config (configs/my-config)"),
            "{text}"
        );
        let mine = folder.join("configs/my-config");
        for file in ["layout.json", &format!("mods/{template}")] {
            let file = mine.join(file).display().to_string();
            assert!(text.contains(&file), "{file}: {text}");
        }
        assert!(cx.debug_bounds(panel).is_some() && cx.debug_bounds(other_panel).is_none());
        // The first tab is the page about modifying the browser, and there is no other.
        assert!(setup.web.open_tabs().is_empty());
        cx.simulate_resize(size(px(1700.), px(2600.)));
        cx.run_until_parked();
        assert!(!copy_what_is_at_the_right(cx).is_empty());
        assert!(!folder.join("configs/my-config-2").exists());
        for nothing in ["layout.json", "mods"] {
            assert!(!folder.join(nothing).exists(), "{nothing}");
        }

        // The first change is used at once, without a restart.
        setup.folder.write(
            "setup/configs/my-config/layout.json",
            r#"{ "pages": true }"#,
        );
        wait_until_saves_are_noticed(cx);
        assert!(cx.debug_bounds(panel).is_none());
        let (text, _) = setup.ask_for_problems(cx);
        assert!(text.starts_with("Config in use: My config"), "{text}");
    }
}

#[gpui::test]
fn a_new_user_hears_why_a_config_can_not_be_made(cx: &mut TestAppContext) {
    let folder = TemporaryFolder::new();
    folder.write(NEW_USER, "");
    // A file where the folder should be.
    folder.write("setup/configs", "");
    let (setup, cx) = open_in(folder, cx);
    click(bounds_of("template vertical-tabs", cx).center(), cx);
    assert!(cx.debug_bounds("problem of first start").is_some());
    assert!(!setup.folder.path().join("setup/settings.json").exists());
    fs::remove_file(setup.folder.path().join("setup/configs")).unwrap();
    click(bounds_of("template vertical-tabs", cx).center(), cx);
    assert!(cx.debug_bounds("panel vertical-tabs").is_some());
}

/// Every JSON file names its schema by a path that leads there.
#[gpui::test]
fn an_editor_explains_the_files(cx: &mut TestAppContext) {
    let (setup, _) = open_test_config(cx);
    let folder = setup.folder.path().join("setup");
    let config = folder.join("configs/checklist");
    let mut files = vec![
        folder.join("settings.json"),
        config.join("config.json"),
        config.join("layout.json"),
        config.join("shortcuts.json"),
    ];
    for mod_folder in fs::read_dir(config.join("mods")).unwrap() {
        files.push(mod_folder.unwrap().path().join("mod.json"));
    }
    assert!(files.len() > 5);
    for file in files {
        let contents: Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
        let schema = contents["$schema"].as_str().expect("it names no schema");
        let schema = file.parent().unwrap().join(schema);
        let schema: Value = serde_json::from_str(&fs::read_to_string(schema).unwrap()).unwrap();
        let name = file.file_name().unwrap().to_str().unwrap();
        assert!(schema["title"].as_str().unwrap().ends_with(name), "{name}");
    }
}

#[gpui::test]
fn your_own_instructions_for_agents_are_kept(cx: &mut TestAppContext) {
    let (setup, _) = open_test_config(&mut cx.new_app());
    let file = "setup/AGENTS.user.md";
    for pointer in ["setup/AGENTS.md", "setup/CLAUDE.md"] {
        assert!(setup.folder.read(pointer).contains("AGENTS.user.md"));
    }
    setup.folder.write(file, "Always answer in French.");
    let (setup, _) = open_again(setup, cx);
    assert_eq!(setup.folder.read(file), "Always answer in French.");
}

/// What an agent does can't be tested here, only that the index and the guide lead it to the
/// instructions, and that those say to ask.
#[gpui::test]
fn an_agent_looks_for_a_site_mod_and_asks(cx: &mut TestAppContext) {
    let (setup, _) = open_test_config(cx);
    let file = "reference/adding-or-building-site-mods.md";
    for pointer in ["setup/AGENTS.md", "setup/SKILL.md"] {
        assert!(setup.folder.read(pointer).contains(file), "{pointer}");
    }
    let instructions = setup.folder.read(&format!("setup/{file}"));
    assert!(instructions.contains("Shall I add it?"));
}

/// macOS draws it, so this only checks that the app is built with the icon that it names.
#[gpui::test]
fn the_app_has_its_own_icon(cx: &mut TestAppContext) {
    open_test_config(cx);
    let details = include_str!("../../macos/Info.plist");
    let name = "describe-browser.icns";
    let names_it = format!("<key>CFBundleIconFile</key>\n    <string>{name}</string>");
    assert!(details.contains(&names_it));
    let copies_it = format!("cp macos/{name} \"$app/Contents/Resources/{name}\"");
    assert!(include_str!("../../make-app.sh").contains(&copies_it));
    assert!(include_bytes!("../../macos/describe-browser.icns").starts_with(b"icns"));
}

#[gpui::test]
fn the_log_lists_what_happened(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    open_new_tabs(1, cx);
    press_keys("cmd-w", cx);
    cx.run_until_parked();
    let lines = read_from("hook-log", "list", &setup, cx);
    let names = lines.as_array().unwrap().iter().rev();
    let names: Vec<_> = names.map(|line| line["name"].as_str().unwrap()).collect();
    // The first tab opens when the browser starts, at the same time as the log does.
    let last = &names[names.len() - 4..];
    assert_eq!(
        last,
        ["tab.onOpen", "tab.onShow", "tab.onClose", "tab.onShow"]
    );
    assert!(names.contains(&"browser.onStart"));
}

#[gpui::test]
fn the_page_is_a_rounded_card_in_a_frame(cx: &mut TestAppContext) {
    let (setup, cx) = open_vertical_tabs(cx);
    let shown = setup.find_shown_tab(cx).expect("a tab should be shown");
    assert_eq!(setup.web.corner_radius_of(shown), 10.);
    let (tabs, left, top) = (
        bounds_of("panel vertical-tabs", cx),
        bounds_of("panel frame-left", cx),
        bounds_of("panel frame-top", cx),
    );
    assert_eq!(left.left(), tabs.right());
    assert_eq!(left.size.width, px(8.));
    assert_eq!(top.size.height, px(8.));
    // With the tabs hidden, the frame is at the edge of the window.
    press_keys("cmd-s", cx);
    assert_eq!(bounds_of("panel frame-left", cx).left(), px(0.));
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

/// Without a tab there is no page to cut the corners from, so the layout draws its shape.
#[gpui::test]
fn without_a_tab_the_page_area_is_still_a_rounded_card(cx: &mut TestAppContext) {
    let folder = TemporaryFolder::new();
    write_config_from_template(&folder, "vertical-tabs");
    let (setup, cx) = open_in(folder, cx);
    assert!(setup.web.open_tabs().is_empty());
    let shape = bounds_of("area without a page", cx);
    assert_eq!(shape, bounds_of("pages", cx));
    assert_eq!(shape.left(), bounds_of("panel frame-left", cx).right());
    press_keys("escape", cx);
    assert_eq!(bounds_of("area without a page", cx), shape);
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

/// The line beside the tabs seems to be at the edge of the page, so the frame between them drags
/// it too. The rest of the frame moves the window, which tests can't do.
#[gpui::test]
fn the_frame_beside_the_tabs_resizes_them(cx: &mut TestAppContext) {
    let (setup, cx) = open_vertical_tabs(cx);
    let left = bounds_of("panel frame-left", cx);
    let tabs = bounds_of(TABS, cx);
    // 4 pixels past the line, further than its own reach.
    drag_to(left.center(), left.center() + point(px(30.), px(0.)), cx);
    assert_eq!(bounds_of(TABS, cx).size.width, tabs.size.width + px(30.));
    // In the corner, where the top strip is on the same line.
    let corner = bounds_of("panel frame-top", cx).origin + point(px(4.), px(4.));
    drag_to(corner, corner + point(px(-20.), px(0.)), cx);
    assert_eq!(bounds_of(TABS, cx).size.width, tabs.size.width + px(10.));
    double_click(bounds_of("panel frame-left", cx).center(), cx);
    assert_eq!(bounds_of(TABS, cx).size.width, tabs.size.width);
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

/// So that nobody adds a hook without a step, or a step without a test.
#[gpui::test]
fn every_hook_has_a_step_and_every_step_a_test(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let types = setup.folder.read("setup/reference/api/core-data.d.ts");
    let hooks = types.lines().filter_map(|line| {
        let (name, _) = line.trim().strip_prefix('"')?.split_once("\"?(")?;
        name.contains(".on").then_some(name)
    });
    let hooks: Vec<_> = hooks.collect();
    assert!(hooks.contains(&"tab.onOpen") && hooks.contains(&"tab.onCloseDecision"));
    let steps = read_from("hooks-checklist", "steps", &setup, cx);
    let steps = steps.as_array().unwrap();
    for hook in hooks {
        let has_step = steps.iter().any(|step| step["hook"] == hook);
        assert!(
            has_step,
            "{hook} has no step in test-config/configs/checklist/mods/hooks-checklist/main.js"
        );
    }
    for step in steps {
        let test = format!("fn {}(cx", step["id"].as_str().unwrap());
        assert!(
            include_str!("tests_of_test_config.rs").contains(&test),
            "there is no test `{test}`"
        );
    }
}

/// The browser draws no line between a panel and the page. The mod draws its own, and the edge can
/// still be dragged, also where the mod draws.
/// The red, yellow and green buttons are in the top row of the tabs, and in the address bar while
/// the tabs are hidden. In full screen macOS has its own.
#[gpui::test]
fn the_window_buttons_follow_the_tabs(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let in_tabs = Some(bounds_of(TABS, cx).origin + point(px(13.), px(15.)));
    assert_eq!(find_system_traffic_light_buttons(cx), in_tabs);
    press_keys("cmd-s", cx);
    watch_for(1000, cx);
    let bar = bounds_of("panel address-bar", cx);
    assert_eq!(bar.left(), px(0.));
    let in_bar = Some(bar.origin + point(px(13.), px(15.)));
    assert_eq!(find_system_traffic_light_buttons(cx), in_bar);
    for in_full_screen in [None, in_bar] {
        cx.update(|window, _| {
            window.toggle_fullscreen();
            window.refresh();
        });
        watch_for(100, cx);
        assert_eq!(find_system_traffic_light_buttons(cx), in_full_screen);
    }
    press_keys("cmd-s", cx);
    watch_for(1000, cx);
    assert_eq!(find_system_traffic_light_buttons(cx), in_tabs);
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

#[gpui::test]
fn lines_between_panels_are_drawn_by_mods(cx: &mut TestAppContext) {
    let (_setup, cx) = open_test_config(cx);
    let tabs = bounds_of(TABS, cx);
    let border = cx.update(|_, cx| cx.theme().border);
    let width = f32::from(tabs.size.width);
    assert_eq!(color_at(TABS, width - 0.5, 300., cx), border);
    assert_ne!(color_at(TABS, width - 1.5, 300., cx), border);
    // No line is drawn over the first pixel of the page, where the browser had one.
    let page = bounds_of("pages", cx);
    let at_page = page.origin + point(px(0.5), px(300.));
    let lines_over_page = cx.update(|window, _| {
        let (at, thin) = (
            at_page.scale(window.scale_factor()),
            px(4.).scale(window.scale_factor()),
        );
        let quads = window.painted_quads();
        let mut quads = quads.iter().filter(|quad| quad.bounds.contains(&at));
        quads.filter(|quad| quad.bounds.size.width < thin).count()
    });
    assert_eq!(lines_over_page, 0);
    // Pressed on the line that the mod draws.
    let from = point(tabs.right() - px(0.5), tabs.top() + px(300.));
    drag_to(from, from + point(px(40.), px(0.)), cx);
    assert_eq!(bounds_of(TABS, cx).size.width, tabs.size.width + px(40.));
}

/// A line that a mod draws wider than the browser's reach to drag it. Near the edge a press drags;
/// further in, the mod gets it.
#[gpui::test]
fn a_wide_line_that_a_mod_draws_can_be_dragged_at_its_edge(cx: &mut TestAppContext) {
    const WIDE_LINE: &str = r#"import { View, div } from "gpui-kit";
import { getPanelPosition } from "core/panel";
import { getTheme } from "core/theme";
export default class WideLine extends View {
  render() {
    const { right } = getPanelPosition();
    return div().relative().size_full()
      .child(div().id("wide-line").absolute().top(0).right(0).h_full().w(5).bg(getTheme().primary)
        .on_mouse_down("left", () => console.log(`pressed beside ${right}`)));
  }
}"#;
    let layout = r#"{ "row": [{ "mod": "side", "size": 200 }, { "pages": true }] }"#;
    let (setup, cx) = open_with(Some(layout), &[("side", WIDE_LINE)], cx);
    let side = bounds_of("panel side", cx);
    setup.take_problems();
    let inside_reach = point(side.right() - px(2.), px(100.));
    drag_to(inside_reach, inside_reach + point(px(30.), px(0.)), cx);
    assert_eq!(bounds_of("panel side", cx).size.width, px(230.));
    assert!(
        setup
            .take_problems()
            .iter()
            .all(|said| !said.contains("pressed"))
    );
    let side = bounds_of("panel side", cx);
    click(point(side.right() - px(4.5), px(100.)), cx);
    assert_eq!(bounds_of("panel side", cx).size.width, px(230.));
    let said = setup.take_problems();
    assert!(
        said.iter()
            .any(|said| said.ends_with("pressed beside pages")),
        "{said:?}"
    );
}

/// What the shell got, without what GPUI's typing in tests sends without a name.
fn read_keys_of_shell(shell: &FakeShell, cx: &mut VisualTestContext) -> Vec<String> {
    let keys = cx.update(|_, cx| shell.read(cx).keys.clone());
    keys.into_iter()
        .filter(|key| !key.starts_with(' '))
        .collect()
}

#[gpui::test]
fn type_into_the_terminal(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let shell = setup.terminals.newest();
    let terminal = bounds_of("terminal main", cx);
    let hook_log = bounds_of("panel hook-log-panel", cx);
    assert_eq!(terminal.bottom(), hook_log.top());
    click(terminal.center(), cx);
    assert!(has_keyboard(&shell, cx));
    cx.simulate_input("ls");
    press_keys("enter ctrl-r escape shift-enter", cx);
    assert_eq!(
        read_keys_of_shell(&shell, cx),
        [
            "l \"l\"",
            "s \"s\"",
            "enter \"\\n\"",
            "ctrl-r with no text",
            "escape with no text",
            // So that Ghostty sends what Shift gives, and zsh doesn't run the line.
            "shift-enter with no text",
        ]
    );
    let shown = setup.find_shown_tab(cx).unwrap();
    assert!(
        !setup
            .web
            .calls(shown)
            .iter()
            .any(|call| call.starts_with("zoom"))
    );

    press_keys("cmd-l", cx);
    assert!(!has_keyboard(&shell, cx));
    assert!(cx.update(|window, _| is_text_field_focused(window)));
    press_keys("cmd-j", cx);
    assert!(has_keyboard(&shell, cx));
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

/// The tools of `test-config/configs/checklist/mods/page-tools-for-agents/tools.js`. The fake
/// web engine runs no JavaScript, so it is given them by name; tests/site_mods_in_webkit.rs
/// runs the mod itself.
const TOOLS_OF_THE_CHECKLIST: [&str; 3] = [
    "checklist_say_hello",
    "checklist_count_words",
    "checklist_change_heading",
];
const EXAMPLE_COM: &str = "https://example.com/*";

/// example.com in a new tab on screen, with the tools that the checklist's site mod gives it.
fn open_example_com_with_tools(setup: &Setup, cx: &mut VisualTestContext) -> TabId {
    let running = setup.web.site_mods.running.borrow();
    let site_mod = &running["page-tools-for-agents"];
    assert_eq!(site_mod.sites, [EXAMPLE_COM]);
    drop(running);
    choose_menu_item("Tabs", "New Tab", cx);
    let tab = newest_tab(setup);
    setup.web.set_url(tab, "https://example.com/", cx);
    setup.web.give_tools(tab, &TOOLS_OF_THE_CHECKLIST);
    tab
}

fn names_of_tools(tab: &Value) -> Vec<&str> {
    let tools = tab["tools"].as_array().map(Vec::as_slice).unwrap_or_default();
    tools.iter().map(|tool| tool["name"].as_str().unwrap()).collect()
}

#[gpui::test]
fn an_agent_asks_for_a_site_and_you_allow_it_for_5_minutes(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let secret = secret_of_newest_shell(&setup, cx);
    open_example_com_with_tools(&setup, cx);
    let waiting = send(&setup, request_pattern(&secret, EXAMPLE_COM), cx);
    let dialog = setup.connection_dialogs.borrow()[0].dialog.clone();
    assert_eq!(dialog.terminal_id, "main");
    assert_eq!(dialog.pattern, EXAMPLE_COM);
    answer_dialog(&setup, crate::page_questions::ConnectionChoice::AllowForAWhile, cx);
    let answer = waiting.try_recv().unwrap();
    assert!(answer.text.starts_with("allowed for 5 minutes, until "), "{}", answer.text);
    let site = format!("site {EXAMPLE_COM} of terminal main").leak();
    assert!(bounds_of("terminal main", cx).contains(&bounds_of(site, cx).center()));
    assert!(cx.debug_bounds(format!("minutes left of {site}").leak()).is_some());
    cx.executor().advance_clock(Duration::from_secs(5 * 60 + 1));
    watch_for(100, cx);
    assert!(cx.debug_bounds(site).is_none());
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

#[gpui::test]
fn an_agent_calls_a_tool_of_an_allowed_page(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let secret = secret_of_newest_shell(&setup, cx);
    let tab = open_example_com_with_tools(&setup, cx);
    let waiting = send(&setup, request_pattern(&secret, EXAMPLE_COM), cx);
    answer_dialog(&setup, crate::page_questions::ConnectionChoice::AllowForAWhile, cx);
    waiting.try_recv().unwrap();
    let listed = list_tabs(&setup, &secret, cx);
    assert_eq!(listed[0]["id"], tab.uuid().to_string());
    assert_eq!(listed[0]["isOnScreen"], true);
    assert_eq!(names_of_tools(&listed[0]), TOOLS_OF_THE_CHECKLIST);
    let answer = ask_about_pages(&setup, call(&secret, tab, "checklist_say_hello", r#"{"name":"Claude"}"#), cx);
    assert_eq!(answer.exit_code, 0, "{}", answer.text);

    let site = format!("site {EXAMPLE_COM} of terminal main");
    click(bounds_of(format!("remove {site}").leak(), cx).center(), cx);
    assert!(cx.debug_bounds(site.leak()).is_none());
    let answer = ask_about_pages(&setup, call(&secret, tab, "checklist_count_words", "{}"), cx);
    assert_eq!(answer.text, crate::page_tools_for_terminals::MAY_NOT_USE_THE_TAB);
}

#[gpui::test]
fn an_agent_with_full_page_access_reads_the_heading_of_a_page(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let secret = secret_of_newest_shell(&setup, cx);
    let tab = open_example_com_with_tools(&setup, cx);
    let script = "return document.querySelector('h1').textContent";
    let refused = crate::page_tools_for_terminals::HAS_NO_FULL_PAGE_ACCESS;
    assert_eq!(ask_about_pages(&setup, run_script(&secret, tab, script), cx).text, refused);
    let waiting = send(&setup, request_full_access(&secret, tab), cx);
    let dialog = setup.full_page_access_dialogs.borrow()[0].dialog.clone();
    let (title, message) = crate::page_questions::describe_full_page_access_dialog(&dialog);
    assert_eq!(title, "Full page access for debugging");
    assert!(message.contains("everything on example.com"), "{message}");
    assert!(message.ends_with("https://example.com/"), "{message}");
    answer_full_page_access_dialog(&setup, crate::page_questions::FullPageAccessChoice::DontAllow, cx);
    assert!(waiting.try_recv().unwrap().text.starts_with("refused"));
    assert_eq!(ask_about_pages(&setup, run_script(&secret, tab, script), cx).text, refused);

    let waiting = send(&setup, request_full_access(&secret, tab), cx);
    answer_full_page_access_dialog(&setup, crate::page_questions::FullPageAccessChoice::AllowFor15Minutes, cx);
    let answer = waiting.try_recv().unwrap();
    assert!(answer.text.starts_with("allowed for 15 minutes, until "), "{}", answer.text);
    let entry = "full access https://example.com of terminal main";
    assert!(bounds_of("terminal main", cx).contains(&bounds_of(entry, cx).center()));
    assert!(cx.debug_bounds("minutes left of full access https://example.com of terminal main").is_some());
    // The fake web engine runs no JavaScript; tests/site_mods_in_webkit.rs runs scripts.
    let heading = crate::browser::OutcomeOfScript::Returned("Example Domain".into());
    setup.web.end_scripts_of_agents_with(tab, heading);
    let answer = ask_about_pages(&setup, run_script(&secret, tab, script), cx);
    let answer: Value = serde_json::from_str(&answer.text).unwrap();
    assert_eq!(answer["result"], "Example Domain");
    click(bounds_of("remove full access https://example.com of terminal main", cx).center(), cx);
    assert!(cx.debug_bounds(entry).is_none());
    assert_eq!(ask_about_pages(&setup, run_script(&secret, tab, script), cx).text, refused);
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

#[gpui::test]
fn an_agent_with_full_page_access_takes_a_picture_of_a_page(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let secret = secret_of_newest_shell(&setup, cx);
    let tab = open_example_com_with_tools(&setup, cx);
    let refused = crate::page_tools_for_terminals::HAS_NO_FULL_PAGE_ACCESS;
    assert_eq!(ask_about_pages(&setup, take_screenshot(&secret, tab), cx).text, refused);
    let waiting = send(&setup, request_full_access(&secret, tab), cx);
    answer_full_page_access_dialog(&setup, crate::page_questions::FullPageAccessChoice::AllowFor15Minutes, cx);
    waiting.try_recv().unwrap();
    let answer = ask_about_pages(&setup, take_screenshot(&secret, tab), cx);
    assert_eq!(answer.exit_code, 0, "{}", answer.text);
    assert!(answer.picture.starts_with(b"\x89PNG"));
    assert!(answer.text.contains("pixels") && answer.text.contains("scrolled to"), "{}", answer.text);
}

#[gpui::test]
fn an_agent_reads_the_skill_of_the_tab_on_screen(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let secret = secret_of_newest_shell(&setup, cx);
    let tab = open_example_com_with_tools(&setup, cx);
    let listed = list_tabs(&setup, &secret, cx);
    assert_eq!(listed[0]["id"], tab.uuid().to_string());
    assert_eq!(listed[0]["skills"][0]["name"], "try-the-example-tools");
    assert_eq!(listed[0]["aboutSkills"], crate::page_tools_for_terminals::A_TAB_WITH_A_SKILL);
    let read = |with_the_tab_on_screen| crate::commands_for_agents::Request::ReadSkill {
        secret: secret.clone(),
        name: "try-the-example-tools".into(),
        with_the_tab_on_screen,
    };
    let answer = ask_about_pages(&setup, read(false), cx);
    assert_eq!(answer.exit_code, 0, "{}", answer.text);
    assert!(answer.text.contains("marmalade"), "{}", answer.text);
    // The prompt: the same, with example.com as the tab on screen.
    let answer = ask_about_pages(&setup, read(true), cx);
    assert!(answer.text.contains("marmalade"), "{}", answer.text);
    assert!(answer.text.contains("address https://example.com/,"), "{}", answer.text);
    assert!(answer.text.contains("It is one of this skill's sites."), "{}", answer.text);
    setup.web.set_url(tab, "https://www.wikipedia.org/", cx);
    assert!(list_tabs(&setup, &secret, cx)[0].get("skills").is_none());
    let copy = setup.web.site_mods.running.borrow()["page-tools-for-agents"].folder.clone();
    assert!(!copy.join("skills").exists());
}

#[gpui::test]
fn always_allow_stays_after_a_restart_of_the_shell(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let secret = secret_of_newest_shell(&setup, cx);
    open_example_com_with_tools(&setup, cx);
    let waiting = send(&setup, request_pattern(&secret, EXAMPLE_COM), cx);
    answer_dialog(&setup, crate::page_questions::ConnectionChoice::AlwaysAllow, cx);
    waiting.try_recv().unwrap();

    cx.update(|_, cx| setup.terminals.newest().end(cx));
    watch_for(500, cx);
    click(bounds_of("terminal main", cx).center(), cx);
    press_keys("enter", cx);
    assert_eq!(setup.terminals.count(), 2);
    let new_secret = secret_of_newest_shell(&setup, cx);
    assert_ne!(new_secret, secret);
    let site = format!("site {EXAMPLE_COM} of terminal main").leak();
    assert!(cx.debug_bounds(site).is_some());
    assert!(cx.debug_bounds(format!("minutes left of {site}").leak()).is_none());
    let listed = list_tabs(&setup, &new_secret, cx);
    assert_eq!(names_of_tools(&listed[0]), TOOLS_OF_THE_CHECKLIST);
    let shown = setup.connection_dialogs.borrow().len();
    let answer = ask_about_pages(&setup, request_pattern(&new_secret, EXAMPLE_COM), cx);
    assert_eq!(answer.text, format!("already allowed: {EXAMPLE_COM}"));
    assert_eq!(setup.connection_dialogs.borrow().len(), shown);
}

#[gpui::test]
fn a_site_that_is_too_wide_is_refused_without_a_dialog(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let secret = secret_of_newest_shell(&setup, cx);
    for (pattern, why) in [("https://*/*", "every site"), ("https://*.com/*", "many people")] {
        let answer = ask_about_pages(&setup, request_pattern(&secret, pattern), cx);
        assert_eq!(answer.exit_code, 1);
        assert!(answer.text.contains(why), "{}", answer.text);
    }
    assert!(setup.connection_dialogs.borrow().is_empty());
}

#[gpui::test]
fn after_dont_ask_again_the_agent_is_told_to_have_you_restart_describe(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let secret = secret_of_newest_shell(&setup, cx);
    let tab = open_example_com_with_tools(&setup, cx);
    let waiting = send(&setup, request_pattern(&secret, EXAMPLE_COM), cx);
    answer_dialog(&setup, crate::page_questions::ConnectionChoice::AlwaysAllow, cx);
    waiting.try_recv().unwrap();
    let waiting = send(&setup, request_pattern(&secret, "https://github.com/*"), cx);
    answer_dialog(&setup, crate::page_questions::ConnectionChoice::DontAskAgain, cx);
    let told = crate::page_tools_for_terminals::RESTART_TO_ASK_AGAIN;
    assert_eq!(waiting.try_recv().unwrap().text, told);
    assert!(told.contains("restart Describe"), "{told}");
    let shown = setup.connection_dialogs.borrow().len();
    assert_eq!(ask_about_pages(&setup, request_pattern(&secret, "https://github.com/*"), cx).text, told);
    assert_eq!(setup.connection_dialogs.borrow().len(), shown);
    let answer = ask_about_pages(&setup, call(&secret, tab, "checklist_count_words", "{}"), cx);
    assert_eq!(answer.exit_code, 0, "{}", answer.text);
}

#[gpui::test]
fn a_terminal_starts_in_the_scratchpad(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let shell = setup.terminals.newest();
    let started_in = cx.update(|_, cx| shell.read(cx).working_directory.clone());
    assert_eq!(started_in, setup.folder.path().join("data/scratchpad"));
    let instructions = std::fs::read_to_string(started_in.join("AGENTS.md")).unwrap();
    assert!(instructions.contains("inside Describe"));
    let setup_folder = setup.folder.path().join("setup");
    assert!(instructions.contains(&setup_folder.display().to_string()));
    assert!(!setup_folder.join("scratchpad").exists());
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

#[gpui::test]
fn a_terminal_keeps_its_shell_while_hidden(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    stop_motion(cx);
    let shell = setup.terminals.newest();
    choose_menu_item("Mods", "Show or Hide the Terminal", cx);
    assert!(cx.debug_bounds("terminal main").is_none());
    assert!(!is_shown(&shell, cx));
    choose_menu_item("Mods", "Show or Hide the Terminal", cx);
    assert!(is_shown(&shell, cx));
    assert!(shell.is_kept());
    assert_eq!(setup.terminals.count(), 1);

    cx.update(|_, cx| shell.end(cx));
    watch_for(500, cx);
    click(bounds_of("terminal main", cx).center(), cx);
    press_keys("enter", cx);
    assert_eq!(setup.terminals.count(), 2);
    let new_shell = setup.terminals.newest();
    assert!(has_keyboard(&new_shell, cx));
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

#[gpui::test]
fn terminals_need_your_permission(cx: &mut TestAppContext) {
    let folder = TemporaryFolder::new();
    folder.write(TERMINALS_NOT_ALLOWED, "");
    let (setup, cx) = open_test_config_in(folder, cx);
    assert_eq!(setup.terminals.count(), 0);
    let terminal = bounds_of("terminal main", cx);
    let button = bounds_of("Turn On Terminals", cx);
    assert!(terminal.contains(&button.center()));
    click(button.center(), cx);
    assert_eq!(setup.terminals.count_kept(), 1);
    assert!(has_keyboard(&setup.terminals.newest(), cx));
    choose_menu_item("Describe", "Allow Terminals", cx);
    assert!(!cx.has_pending_prompt());
    assert_eq!(setup.terminals.count_kept(), 0);
    choose_menu_item("Describe", "Allow Terminals", cx);
    assert_eq!(
        cx.pending_prompt().map(|(title, _)| title).as_deref(),
        Some("Allow terminals?")
    );
    press_in_dialog("Allow", cx);
    assert_eq!(setup.terminals.count_kept(), 1);
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

/// What `test-config/configs/checklist/mods/run-a-test-command/background.js` sends when you
/// press its button. The fake web engine runs no JavaScript; tests/site_mods_in_webkit.rs runs
/// the mod itself.
const TEST_COMMAND: &str = r#"{"command":"echoTestCommand","arguments":["Hello from /bin/echo.","$(not a shell); rm -rf ~"]}"#;

/// example.com in a new tab on screen, in the window in front, and what pressing “Run the test
/// command” there gives back: `None` while a dialog asks.
fn press_run_the_test_command(setup: &Setup, cx: &mut VisualTestContext) -> Option<Result<String, String>> {
    let background = include_str!("../../test-config/configs/checklist/mods/run-a-test-command/background.js");
    assert!(background.contains(r#"command: "echoTestCommand""#));
    assert!(background.contains(r#"arguments: ["Hello from /bin/echo.", "$(not a shell); rm -rf ~"]"#));
    choose_menu_item("Tabs", "New Tab", cx);
    setup.web.set_url(newest_tab(setup), "https://example.com/", cx);
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    let answer = setup.web.site_mods.send_message("run-a-test-command", TEST_COMMAND);
    cx.run_until_parked();
    answer.take()
}

fn answer_command_dialog(setup: &Setup, choice: crate::page_questions::CommandChoice, cx: &mut VisualTestContext) {
    let dialogs = setup.command_dialogs.borrow();
    let open = dialogs.iter().rev().find(|dialog| dialog.answer.borrow().is_some());
    let sender = open.expect("a dialog is open").answer.borrow_mut().take().unwrap();
    drop(dialogs);
    sender.send(choice).unwrap();
    cx.run_until_parked();
}

/// What the page shows: what echo printed.
fn assert_echo_printed(answer: Option<Result<String, String>>) {
    let answer: Value = serde_json::from_str(&answer.expect("answered").expect("worked")).unwrap();
    let printed = "Hello from /bin/echo. $(not a shell); rm -rf ~\n";
    assert_eq!(answer, serde_json::json!({ "exitCode": 0, "stdout": printed, "stderr": "" }));
}

#[gpui::test]
fn a_site_mod_runs_a_command_until_the_browser_quits(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let running = setup.web.site_mods.running.borrow()["run-a-test-command"].clone();
    assert_eq!(running.sites, [EXAMPLE_COM]);
    assert!(running.permissions.contains(&"nativeMessaging".to_string()));
    assert!(press_run_the_test_command(&setup, cx).is_none());
    let dialog = setup.command_dialogs.borrow()[0].dialog.clone();
    assert_eq!(dialog.title_of_mod, "Run a test command");
    assert_eq!(dialog.program, "/bin/echo");
    let (title, message) = crate::page_questions::describe_command_dialog(&dialog);
    assert_eq!(title, "“Run a test command” wants to run a program");
    assert!(message.contains("/bin/echo with arguments it chooses, and read what it prints"));
    let waiting = setup.web.site_mods.send_message("run-a-test-command", TEST_COMMAND);
    answer_command_dialog(&setup, crate::page_questions::CommandChoice::AllowUntilQuit, cx);
    assert_echo_printed(waiting.take());
    let started = setup.programs.started.borrow()[0].clone();
    let arguments = ["Hello from /bin/echo.", "$(not a shell); rm -rf ~"].map(String::from);
    assert_eq!(started, (PathBuf::from("/bin/echo"), arguments.to_vec()));
    assert_echo_printed(press_run_the_test_command(&setup, cx));
    assert_eq!(setup.command_dialogs.borrow().len(), 1);
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

#[gpui::test]
fn a_site_mod_runs_a_command_for_5_minutes(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    assert!(press_run_the_test_command(&setup, cx).is_none());
    answer_command_dialog(&setup, crate::page_questions::CommandChoice::AllowForAWhile, cx);
    assert_echo_printed(press_run_the_test_command(&setup, cx));
    assert_eq!(setup.command_dialogs.borrow().len(), 1);
    cx.executor().advance_clock(Duration::from_secs(5 * 60 + 1));
    assert!(press_run_the_test_command(&setup, cx).is_none());
    assert_eq!(setup.command_dialogs.borrow().len(), 2);
}

#[gpui::test]
fn don_t_allow_refuses_a_site_mod_s_program_until_you_quit(cx: &mut TestAppContext) {
    let mut first = cx.new_app();
    let (setup, window) = open_test_config(&mut first);
    let (_, message) = crate::page_questions::describe_command_dialog(&crate::page_questions::CommandDialog {
        title_of_mod: "Run a test command".into(),
        program: "/bin/echo".into(),
    });
    assert!(message.ends_with("Don't Allow refuses it until you quit Describe."), "{message}");
    assert!(press_run_the_test_command(&setup, window).is_none());
    let waiting = setup.web.site_mods.send_message("run-a-test-command", TEST_COMMAND);
    answer_command_dialog(&setup, crate::page_questions::CommandChoice::DontAllow, window);
    let refused = Some(Err(crate::commands_of_site_mods::REFUSED_UNTIL_THE_BROWSER_QUITS.to_string()));
    assert_eq!(waiting.take(), refused);
    for _ in 0..2 {
        assert_eq!(press_run_the_test_command(&setup, window), refused);
    }
    assert_eq!(setup.command_dialogs.borrow().len(), 1);
    assert!(setup.programs.started.borrow().is_empty());
    let (setup, cx) = open_again(setup, cx);
    assert!(press_run_the_test_command(&setup, cx).is_none());
    assert_eq!(setup.command_dialogs.borrow().len(), 1);
}

#[gpui::test]
fn an_agent_s_question_waits_behind_a_site_mod_s_question(cx: &mut TestAppContext) {
    let (setup, cx) = open_test_config(cx);
    let secret = secret_of_newest_shell(&setup, cx);
    assert!(press_run_the_test_command(&setup, cx).is_none());
    let waiting = setup.web.site_mods.send_message("run-a-test-command", TEST_COMMAND);
    cx.executor().advance_clock(Duration::from_secs(10));
    let connection = send(&setup, request_pattern(&secret, "https://github.com/*"), cx);
    cx.executor().advance_clock(Duration::from_secs(5));
    cx.run_until_parked();
    assert!(setup.connection_dialogs.borrow().is_empty());
    answer_command_dialog(&setup, crate::page_questions::CommandChoice::AllowUntilQuit, cx);
    assert_echo_printed(waiting.take());
    assert_eq!(setup.connection_dialogs.borrow().len(), 1);
    assert_eq!(setup.connection_dialogs.borrow()[0].dialog.pattern, "https://github.com/*");
    answer_dialog(&setup, crate::page_questions::ConnectionChoice::DontAllow, cx);
    assert!(connection.try_recv().unwrap().text.starts_with("refused"));
}

#[gpui::test]
fn a_restart_forgets_the_commands_of_site_mods_but_not_the_sites_of_terminals(cx: &mut TestAppContext) {
    let mut first = cx.new_app();
    let (setup, window) = open_test_config(&mut first);
    assert!(press_run_the_test_command(&setup, window).is_none());
    answer_command_dialog(&setup, crate::page_questions::CommandChoice::AllowUntilQuit, window);
    let secret = secret_of_newest_shell(&setup, window);
    let waiting = send(&setup, request_pattern(&secret, EXAMPLE_COM), window);
    answer_dialog(&setup, crate::page_questions::ConnectionChoice::AlwaysAllow, window);
    waiting.try_recv().unwrap();

    let (setup, cx) = open_again(setup, cx);
    assert!(press_run_the_test_command(&setup, cx).is_none());
    assert_eq!(setup.command_dialogs.borrow().len(), 1);
    let site = format!("site {EXAMPLE_COM} of terminal main").leak();
    assert!(cx.debug_bounds(site).is_some());
    assert!(cx.debug_bounds(format!("minutes left of {site}").leak()).is_none());
}
