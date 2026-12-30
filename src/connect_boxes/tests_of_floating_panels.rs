//! Menu items and floating panels, from `layout.json` to the browser and mods. Like the
//! tests beside this, these go all the way round, with only the web engine faked.

use super::{
    tests::*, tests_of_test_config::watch_for, tests_of_vertical_tabs_template::open_vertical_tabs,
};
use crate::{
    mod_list_window::read_open_mod_list, styled_components_for_mods::is_text_field_focused,
};
use gpui::{
    Action, Modifiers, OwnedMenu, OwnedMenuItem, TestAppContext, VisualTestContext, point, px,
};

/// The name of each menu, and the title of each item with whether it can be chosen. A line
/// is "-".
pub(super) fn read_menus(cx: &mut VisualTestContext) -> Vec<(String, Vec<(String, bool)>)> {
    let menus = cx.update(|_, cx| cx.get_menus()).unwrap().into_iter();
    let describe = |item: &OwnedMenuItem| match item {
        OwnedMenuItem::Action { name, disabled, .. } => (name.clone(), !disabled),
        OwnedMenuItem::Submenu(menu) => (menu.name.to_string(), !menu.disabled),
        _ => ("-".into(), false),
    };
    menus
        .map(|menu| {
            let items = menu.items.iter().map(describe).collect();
            (menu.name.to_string(), items)
        })
        .collect()
}

/// `menu` is the name of a menu at the top, or of one inside such a menu.
pub(super) fn find_menu(menu: &str, cx: &mut VisualTestContext) -> Option<OwnedMenu> {
    let menus = cx.update(|_, cx| cx.get_menus()).unwrap();
    let inside = |menu: OwnedMenu| {
        let submenus = menu.items.clone().into_iter();
        let submenus = submenus.filter_map(|item| match item {
            OwnedMenuItem::Submenu(submenu) => Some(submenu),
            _ => None,
        });
        std::iter::once(menu).chain(submenus.collect::<Vec<_>>())
    };
    menus
        .into_iter()
        .flat_map(inside)
        .find(|it| it.name == menu)
}

pub(super) fn find_in_menu(
    menu: &str,
    title: &str,
    cx: &mut VisualTestContext,
) -> Option<Box<dyn Action>> {
    find_menu(menu, cx)?
        .items
        .into_iter()
        .find_map(|item| match item {
            OwnedMenuItem::Action { name, action, .. } if name == title => Some(action),
            _ => None,
        })
}

/// Whether macOS would let you choose it. It asks the same.
pub(super) fn can_choose(menu: &str, title: &str, cx: &mut VisualTestContext) -> bool {
    let action = find_in_menu(menu, title, cx).unwrap();
    cx.update(|window, cx| window.is_action_available(&*action, cx))
}

pub(super) fn choose_menu_item(menu: &str, title: &str, cx: &mut VisualTestContext) {
    let action = find_in_menu(menu, title, cx);
    let action = action.unwrap_or_else(|| panic!("no {title} in {menu}"));
    cx.update(|window, cx| window.dispatch_action(action, cx));
    cx.run_until_parked();
}

pub(super) fn is_floating_panel_open(cx: &mut VisualTestContext) -> bool {
    cx.debug_bounds("floating panel").is_some()
}

/// A mod with a text field, which says with `console.log` what it has when you press Enter.
const FIELD: &str = r#"import { View, div } from "gpui-kit";
import { closeFloatingPanel } from "core/panel";
import { getOpenTabs, openTab, showTab } from "core/tabs";
import { TextField, TextFieldState, IconButton } from "core/ui";
export default class Mine extends View {
  init() {
    this.field = TextFieldState.new("");
    this.field.on("submit", () => this.submit());
  }
  submit() {
    const text = this.field.value();
    console.log(`typed ${text}`);
    if (text.includes("open")) openTab("https://example.com/opened");
    if (text.includes("show")) showTab(getOpenTabs()[0].id);
    if (text.includes("close")) closeFloatingPanel();
  }
  render() {
    return div().id("all").size_full()
      .child(IconButton.new("before", "x").on_click(() => console.log("button")))
      .child(TextField.new(this.field));
  }
}"#;

const FLOATING_FIELD: &str = r#"{
  "row": [{ "mod": "vertical-tabs", "size": 240 }, { "column": [
    { "mod": "address-bar", "size": 44 }, { "pages": true }
  ] }],
  "floating": [
    { "mod": "field", "width": 400, "height": 200 },
    { "mod": "address-bar", "width": 5000, "height": 100 }
  ],
  "menu": { "mods": [
    { "title": "Field", "action": "field.openFloatingPanel" },
    { "title": "Address", "action": "address-bar.openFloatingPanel" }
  ] }
}"#;

fn open_floating_field(cx: &mut TestAppContext) -> (Setup, &mut VisualTestContext) {
    let (setup, cx) = open_with(Some(FLOATING_FIELD), &[("field", FIELD)], cx);
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 0, "{text}");
    (setup, cx)
}

/// What the mod said since the last time.
fn take_said(setup: &Setup) -> Vec<String> {
    let said = setup.take_problems().into_iter();
    said.filter_map(|said| Some(said.strip_prefix("field info: ")?.to_string()))
        .collect()
}

#[gpui::test]
fn the_shipped_menus_work(cx: &mut TestAppContext) {
    let (setup, cx) = open(None, cx);
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 0, "{text}");
    let items = |titles: &[&str]| -> Vec<(String, bool)> {
        let titles = titles.iter();
        titles
            .map(|title| (title.to_string(), *title != "-"))
            .collect()
    };
    let expected = [
        (
            "Describe",
            items(&[
                "Check for Updates…",
                "-",
                "Allow Terminals",
                "-",
                "Quit Describe",
            ]),
        ),
        ("Edit", items(&["Cut", "Copy", "Paste", "Select All"])),
        (
            "Tabs",
            items(&[
                "New Tab",
                "Close Tab",
                "Reopen Closed Tab",
                "Show Downloads…",
            ]),
        ),
        (
            "Mods",
            items(&[
                "Modify Your Browser…",
                "Show All Mods…",
                "-",
                "Load Config",
                "New Config from Template",
                "-",
                "Restart Browser",
                "Restart in Safe Mode",
            ]),
        ),
    ];
    assert_eq!(read_menus(cx), expected.map(|(name, it)| (name.into(), it)));
    for (title, tabs) in [("New Tab", 2), ("Close Tab", 1), ("Reopen Closed Tab", 2)] {
        assert!(can_choose("Tabs", title, cx));
        choose_menu_item("Tabs", title, cx);
        assert_eq!(setup.web.open_tabs().len(), tabs, "{title}");
    }
    choose_menu_item("Mods", "Show All Mods…", cx);
    assert!(cx.update(|_, cx| read_open_mod_list(cx)).is_some());
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

/// Each time in a tab of its own, also in a config without menu items of its own.
#[gpui::test]
fn check_for_updates_opens_the_website_in_a_new_tab(cx: &mut TestAppContext) {
    let (setup, cx) = open_with(Some(r#"{ "pages": true }"#), &[], cx);
    for opened in 1..=2 {
        let tabs = setup.web.open_tabs().len();
        assert!(can_choose("Describe", "Check for Updates…", cx));
        choose_menu_item("Describe", "Check for Updates…", cx);
        assert_eq!(setup.web.open_tabs().len(), tabs + 1, "time {opened}");
        let newest = *setup.web.open_tabs().last().unwrap();
        let calls = setup.web.calls(newest);
        let website = "https://describebrowser.com";
        assert!(calls.iter().any(|call| call.contains(website)), "{calls:?}");
    }
}

#[gpui::test]
fn without_items_only_the_fixed_ones_are_there(cx: &mut TestAppContext) {
    let (_setup, cx) = open_with(Some(r#"{ "pages": true }"#), &[], cx);
    let menus = read_menus(cx);
    let names: Vec<_> = menus.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["Describe", "Edit", "Mods"]);
    let fixed = [
        "Modify Your Browser…",
        "Show All Mods…",
        "-",
        "Load Config",
        "New Config from Template",
        "-",
        "Restart Browser",
        "Restart in Safe Mode",
    ];
    assert_eq!(menus[2].1, fixed.map(|title| (title.into(), title != "-")));
}

#[gpui::test]
fn with_your_files_ignored_the_menus_are_the_shipped_ones(cx: &mut TestAppContext) {
    let folder = crate::temporary_folder::TemporaryFolder::new();
    folder.write("setup/configs/test/layout.json", FLOATING_FIELD);
    folder.write(IGNORE_YOUR_FILES, "");
    let (_setup, cx) = open_in(folder, cx);
    let expected = [
        ("Modify Your Browser…".into(), true),
        ("Show All Mods…".into(), true),
        ("-".into(), false),
        ("Load Config".into(), true),
        ("New Config from Template".into(), true),
        ("-".into(), false),
        ("Restart Browser".into(), true),
        ("Restart With Your Config".into(), true),
    ];
    assert_eq!(read_menus(cx)[3].1, expected);
}

#[gpui::test]
fn a_menu_item_is_grey_until_its_action_exists(cx: &mut TestAppContext) {
    let layout = r#"{ "pages": true, "menu": { "mods": [
        { "title": "Hello", "action": "mine.hello" },
        { "title": "Needs", "action": "tab-opener.openTypedText" },
        { "title": "Float", "action": "vertical-tabs.openFloatingPanel" }
    ] } }"#;
    let (setup, cx) = open_with(Some(layout), &[], cx);
    for title in ["Hello", "Needs", "Float"] {
        assert!(!can_choose("Mods", title, cx), "{title}");
    }
    assert!(cx.debug_bounds("menu-problems").is_some());
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 1);
    for expected in [
        "Broken menu item \"Hello\" in ",
        "setup/configs/test/layout.json: there is no mod \"mine\"",
        "layout.json: tab-opener.openTypedText must be told something.",
        "layout.json: \"vertical-tabs\" can't float yet. Add { \"mod\": \"vertical-tabs\"",
    ] {
        assert!(text.contains(expected), "{expected}: {text}");
    }
    let hello = "let times = 0; export default { actions: { hello() {
        if (++times === 1) throw new Error('oh no'); } } };";
    write_mod_of_kind(&setup.folder, "data", "mine", hello);
    let (text, _) = setup.ask_for_problems(cx);
    assert!(!text.contains("\"Hello\""), "{text}");
    assert!(can_choose("Mods", "Hello", cx));

    // A failure is told until it works.
    choose_menu_item("Mods", "Hello", cx);
    let (text, _) = setup.ask_for_problems(cx);
    let expected = "Menu item \"Hello\" failed: mine.hello() failed: ";
    assert!(text.contains(expected), "{text}");
    choose_menu_item("Mods", "Hello", cx);
    let (text, _) = setup.ask_for_problems(cx);
    assert!(!text.contains("\"Hello\""), "{text}");
}

#[gpui::test]
fn a_layout_with_a_mistake_changes_no_menu(cx: &mut TestAppContext) {
    let (setup, cx) = open_floating_field(cx);
    let before = read_menus(cx);
    let wrong = FLOATING_FIELD.replace("\"title\": \"Field\",", "");
    setup.folder.write("setup/configs/test/layout.json", &wrong);
    let (text, _) = setup.ask_for_problems(cx);
    assert!(text.contains("entry 1 of \"mods\" in \"menu\""), "{text}");
    assert_eq!(read_menus(cx), before);
    choose_menu_item("Mods", "Field", cx);
    assert!(is_floating_panel_open(cx));
}

#[gpui::test]
fn a_floating_panel_has_the_keyboard_and_gives_it_back(cx: &mut TestAppContext) {
    let (setup, cx) = open_floating_field(cx);
    let tab = setup.web.open_tabs()[0];
    // From the address bar, and back to it.
    press_keys("cmd-l", cx);
    cx.simulate_input("first.example");
    choose_menu_item("Mods", "Field", cx);
    cx.simulate_input("a");
    press_keys("enter", cx);
    assert_eq!(take_said(&setup), ["typed a"]);
    // Opening it again changes nothing.
    choose_menu_item("Mods", "Field", cx);
    cx.simulate_input("b");
    press_keys("enter", cx);
    assert_eq!(take_said(&setup), ["typed ab"]);
    press_keys("escape", cx);
    assert!(!is_floating_panel_open(cx));
    press_keys("enter", cx);
    assert!(take_said(&setup).is_empty());
    let last_call = setup.web.calls(tab).pop().unwrap();
    assert_eq!(last_call, "load https://first.example");

    // Nothing is left from the last time.
    choose_menu_item("Mods", "Field", cx);
    cx.simulate_input("close");
    press_keys("enter", cx);
    assert_eq!(take_said(&setup), ["typed close"]);
    assert!(!is_floating_panel_open(cx));
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

#[gpui::test]
fn a_tab_that_the_mod_shows_gets_the_keyboard_afterwards(cx: &mut TestAppContext) {
    // With one key, the panel closes only after the page wanted the keyboard.
    for (typed, closes_itself) in [("open", false), ("open close", true), ("show", false)] {
        let mut cx = cx.new_app();
        let (setup, cx) = open_floating_field(&mut cx);
        press_keys("cmd-n cmd-l", cx);
        let tabs = setup.web.open_tabs();
        choose_menu_item("Mods", "Field", cx);
        cx.simulate_input(typed);
        press_keys("enter", cx);
        assert_eq!(is_floating_panel_open(cx), !closes_itself);
        if !closes_itself {
            // It still has the keyboard, so that Escape closes it.
            cx.simulate_input("!");
            press_keys("enter", cx);
            assert_eq!(
                take_said(&setup).last().unwrap(),
                &format!("typed {typed}!")
            );
            press_keys("escape", cx);
            assert!(!is_floating_panel_open(cx));
        }
        // The address bar would hear this otherwise.
        let shown = match typed {
            "show" => tabs[0],
            _ => *setup.web.open_tabs().last().unwrap(),
        };
        let calls = setup.web.calls(shown);
        cx.simulate_input("x");
        press_keys("enter", cx);
        assert_eq!(setup.web.calls(shown), calls);
        assert_eq!(setup.find_shown_tab(cx), Some(shown));
    }
}

#[gpui::test]
fn one_floating_panel_at_a_time_and_never_larger_than_the_window(cx: &mut TestAppContext) {
    let (setup, cx) = open_floating_field(cx);
    choose_menu_item("Mods", "Field", cx);
    let field = bounds_of("floating panel", cx);
    assert_eq!((field.size.width, field.size.height), (px(400.), px(200.)));
    let window = cx.update(|window, _| window.viewport_size());
    assert_eq!(field.center(), point(window.width / 2., window.height / 2.));

    choose_menu_item("Mods", "Address", cx);
    assert!(cx.debug_bounds("panel floating field").is_none());
    let address = bounds_of("floating panel", cx);
    assert!(address.size.width < window.width && address.left() > px(0.));
    // The same mod in a row still has a panel of its own.
    assert!(cx.debug_bounds("panel address-bar").is_some());

    // If it doesn't float any more, it is gone.
    let only_field = FLOATING_FIELD.replace("\"width\": 400", "\"width\": 300");
    setup
        .folder
        .write("setup/configs/test/layout.json", &only_field);
    assert_eq!(setup.ask_for_problems(cx).1, 0);
    assert!(is_floating_panel_open(cx));
    let without = r#"{ "row": [{ "mod": "vertical-tabs", "size": 240 }, { "pages": true }] }"#;
    setup
        .folder
        .write("setup/configs/test/layout.json", without);
    assert_eq!(setup.ask_for_problems(cx).1, 0);
    assert!(!is_floating_panel_open(cx));
    press_keys("cmd-n", cx);
    assert_eq!(setup.web.open_tabs().len(), 2);
}

#[gpui::test]
fn a_click_outside_only_closes_the_panel(cx: &mut TestAppContext) {
    let (setup, cx) = open_floating_field(cx);
    press_keys("cmd-n", cx);
    let tabs = setup.web.open_tabs();
    choose_menu_item("Mods", "Field", cx);
    // Inside, nothing closes.
    click(bounds_of("panel floating field", cx).center(), cx);
    assert!(is_floating_panel_open(cx));
    // The first tab in the list.
    click(point(px(60.), px(middle_of_row(0))), cx);
    assert!(!is_floating_panel_open(cx));
    assert_eq!(setup.find_shown_tab(cx), Some(tabs[1]));
    click(point(px(60.), px(middle_of_row(0))), cx);
    assert_eq!(setup.find_shown_tab(cx), Some(tabs[0]));
}

#[gpui::test]
fn closing_an_ordinary_panel_does_nothing(cx: &mut TestAppContext) {
    let layout = r#"{
        "row": [{ "mod": "field", "size": 240 }, { "pages": true }],
        "floating": [{ "mod": "field", "width": 400, "height": 200 }],
        "menu": { "mods": [{ "title": "Field", "action": "field.openFloatingPanel" }] }
    }"#;
    let (setup, cx) = open_with(Some(layout), &[("field", FIELD)], cx);
    choose_menu_item("Mods", "Field", cx);
    assert!(is_floating_panel_open(cx));
    press_keys("escape", cx);
    click(point(px(60.), px(50.)), cx);
    cx.simulate_input("close");
    press_keys("enter", cx);
    assert_eq!(take_said(&setup), ["typed close"]);
    assert!(cx.debug_bounds("panel field").is_some());
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

#[gpui::test]
fn a_mistake_is_still_told_after_the_panel_closed(cx: &mut TestAppContext) {
    let (setup, cx) = open_floating_field(cx);
    let cannot_draw = FIELD.replace("return div()", "return oh_no()");
    setup.write_mod("field", &cannot_draw);
    setup.ask_for_problems(cx);
    choose_menu_item("Mods", "Field", cx);
    assert!(cx.debug_bounds("mod-problems").is_some());
    press_keys("escape", cx);
    assert!(!is_floating_panel_open(cx));
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 1, "{text}");
    assert!(text.contains("oh_no"), "{text}");
    setup.write_mod("field", FIELD);
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 0, "{text}");
}

#[gpui::test]
fn the_action_of_the_browser_wins_and_that_is_told(cx: &mut TestAppContext) {
    let own_action = FIELD.replace(
        "  init() {",
        "  actions = { openFloatingPanel: () => console.log('mine') };\n  init() {",
    );
    let (setup, cx) = open_with(Some(FLOATING_FIELD), &[("field", &own_action)], cx);
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 0, "{text}");
    assert!(
        text.contains("field: its action \"openFloatingPanel\" never runs"),
        "{text}"
    );
    choose_menu_item("Mods", "Field", cx);
    choose_menu_item("Mods", "Field", cx);
    assert!(is_floating_panel_open(cx));
    assert!(take_said(&setup).is_empty());
}

#[gpui::test]
fn a_panel_that_freezes_can_be_closed_and_stays_stopped(cx: &mut TestAppContext) {
    let (setup, cx) = open_floating_field(cx);
    let freezes = FIELD.replace("submit() {", "submit() { while (true) {}");
    setup.write_mod("field", &freezes);
    assert_eq!(setup.ask_for_problems(cx).1, 0);
    for _ in 0..2 {
        choose_menu_item("Mods", "Field", cx);
        press_keys("enter", cx);
        setup.ask_for_problems(cx);
        press_keys("escape", cx);
        assert!(!is_floating_panel_open(cx));
    }
    choose_menu_item("Mods", "Field", cx);
    assert!(cx.debug_bounds("mod-problems").is_some());
    let close = bounds_of("close floating panel", cx).center();
    cx.simulate_click(close, Modifiers::default());
    cx.run_until_parked();
    assert!(!is_floating_panel_open(cx));
    assert_eq!(setup.ask_for_problems(cx).1, 1);
}

/// Like `FIELD`, for a frameless panel: one box with a background, as wide as `WIDTH` says.
const BOX: &str = r#"import { View, div } from "gpui-kit";
import { h_flex } from "gpui-base";
import { getTheme } from "core/theme";
import { TextField, TextFieldState } from "core/ui";
export default class Box extends View {
  init() {
    this.field = TextFieldState.new("");
    this.field.on("submit", () => console.log(`typed ${this.field.value()}`));
  }
  render() {
    return h_flex().id("box").w(WIDTH).p(10).gap(4).rounded(12).bg(getTheme().background)
      .child(TextField.new(this.field).flex_1())
      .child(div().flex_none().child("1/12"));
  }
}"#;

fn write_box(width: &str) -> String {
    BOX.replace("WIDTH", width)
}

/// `field` and `other` stay in a corner, and `asks` closes with a click outside.
const CORNERS: &str = r#"{
  "row": [{ "mod": "vertical-tabs", "size": 240 }, { "column": [
    { "mod": "address-bar", "size": 44 }, { "pages": true }
  ] }],
  "floating": [
    { "mod": "field", "position": "topRight", "frameless": true, "closeOnClickOutside": false },
    { "mod": "other", "position": "POSITION", "frameless": true, "closeOnClickOutside": false },
    { "mod": "asks", "frameless": true }
  ],
  "menu": { "mods": [
    { "title": "Field", "action": "field.openFloatingPanel" },
    { "title": "Other", "action": "other.openFloatingPanel" },
    { "title": "Asks", "action": "asks.openFloatingPanel" }
  ] }
}"#;

fn open_corners<'a>(
    position_of_other: &str,
    width: &str,
    cx: &'a mut TestAppContext,
) -> (Setup, &'a mut VisualTestContext) {
    let layout = CORNERS.replace("POSITION", position_of_other);
    let code = write_box(width);
    let mods = [("field", &*code), ("other", &*code), ("asks", &*code)];
    let (setup, cx) = open_with(Some(&layout), &mods, cx);
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 0, "{text}");
    (setup, cx)
}

const FIELD_PANEL: &str = "panel floating field";
const OTHER_PANEL: &str = "panel floating other";
const ASKS_PANEL: &str = "panel floating asks";

#[gpui::test]
fn a_panel_in_a_corner_lets_you_use_everything_else(cx: &mut TestAppContext) {
    let (setup, cx) = open_corners("topLeft", "300", cx);
    press_keys("cmd-n", cx);
    let tabs = setup.web.open_tabs();
    choose_menu_item("Mods", "Field", cx);
    let pages = bounds_of("pages", cx);
    let panel = bounds_of(FIELD_PANEL, cx);
    assert_eq!(panel.size.width, px(300.));
    assert_eq!(
        pages.top_right() - panel.top_right(),
        point(px(12.), px(-12.))
    );
    // It has the keyboard at once.
    cx.simulate_input("a");
    press_keys("enter", cx);
    assert_eq!(take_said(&setup), ["typed a"]);

    // The list of tabs hears a click, and the panel stays. Then the page has the keyboard,
    // also Escape. That a real page hears clicks can't be tried here.
    click(point(px(60.), px(middle_of_row(0))), cx);
    assert_eq!(setup.find_shown_tab(cx), Some(tabs[0]));
    cx.simulate_input("b");
    press_keys("enter escape", cx);
    assert!(take_said(&setup).is_empty());
    click(panel.origin + point(px(-2.), px(5.)), cx);
    assert!(cx.debug_bounds(FIELD_PANEL).is_some());

    // Its action gives it the keyboard again, with what was there. Then Escape closes it.
    choose_menu_item("Mods", "Field", cx);
    cx.simulate_input("c");
    press_keys("enter escape", cx);
    assert_eq!(take_said(&setup), ["typed ac"]);
    assert!(cx.debug_bounds(FIELD_PANEL).is_none());
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

#[gpui::test]
fn each_position_has_one_panel_that_stays(cx: &mut TestAppContext) {
    let mut first = cx.new_app();
    let (_setup, window) = open_corners("bottomLeft", "300", &mut first);
    choose_menu_item("Mods", "Field", window);
    choose_menu_item("Mods", "Other", window);
    assert!(window.debug_bounds(FIELD_PANEL).is_some());
    let (pages, other) = (bounds_of("pages", window), bounds_of(OTHER_PANEL, window));
    let distance = other.bottom_left() - pages.bottom_left();
    assert_eq!(distance, point(px(12.), px(-12.)));
    // One that closes by itself is above both, and they are still there afterwards.
    choose_menu_item("Mods", "Asks", window);
    let asks = bounds_of(ASKS_PANEL, window);
    let middle = window.update(|window, _| window.viewport_size());
    assert_eq!(asks.center(), point(middle.width / 2., middle.height / 2.));
    click(pages.center() + point(px(0.), px(100.)), window);
    assert!(window.debug_bounds(ASKS_PANEL).is_none());
    assert!(window.debug_bounds(FIELD_PANEL).is_some());
    assert!(window.debug_bounds(OTHER_PANEL).is_some());
    // Opening one that stays closes it too.
    choose_menu_item("Mods", "Asks", window);
    choose_menu_item("Mods", "Field", window);
    assert!(window.debug_bounds(ASKS_PANEL).is_none());

    let (_setup, cx) = open_corners("topRight", "300", cx);
    choose_menu_item("Mods", "Field", cx);
    choose_menu_item("Mods", "Other", cx);
    assert!(cx.debug_bounds(FIELD_PANEL).is_none());
    assert!(cx.debug_bounds(OTHER_PANEL).is_some());
}

#[gpui::test]
fn a_frameless_panel_is_as_large_as_its_mod_and_fits_in_the_window(cx: &mut TestAppContext) {
    let (setup, cx) = open_corners("topLeft", "\"20rem\"", cx);
    choose_menu_item("Mods", "Field", cx);
    let small = bounds_of(FIELD_PANEL, cx);
    assert_eq!(small, bounds_of("floating panel", cx));
    assert!(cx.debug_bounds("close floating panel").is_none());
    // It follows the font.
    let theme = |size: f32| {
        let colors = r##""background": "#ffffff", "foreground": "#000000", "primary": "#0000ff""##;
        format!(r#"{{ "colors": {{ {colors} }}, "font": {{ "size": {size} }} }}"#)
    };
    let mut widths = Vec::new();
    for size in [11., 18.] {
        let file = "setup/configs/test/themes/default-light.json";
        setup.folder.write(file, &theme(size));
        wait_until_saves_are_noticed(cx);
        let panel = bounds_of(FIELD_PANEL, cx);
        widths.push(f32::from(panel.size.width) / size);
        assert!(panel.size.height > px(size) && panel.size.height >= px(52.));
    }
    assert!((widths[0] - widths[1]).abs() < 0.1, "{widths:?}");

    // Wider than the page, also what the mod draws itself.
    let code = write_box("5000").replace("return h_flex()", "return h_flex().h(3000)");
    setup.write_mod("field", &code);
    wait_until_saves_are_noticed(cx);
    let (pages, panel) = (bounds_of("pages", cx), bounds_of(FIELD_PANEL, cx));
    assert_eq!(panel.left() - pages.left(), px(12.));
    assert_eq!(pages.bottom() - panel.bottom(), px(12.));
    let contents = bounds_of("mod-contents", cx);
    assert!(contents.size.width <= pages.size.width, "{contents:?}");
}

#[gpui::test]
fn a_broken_frameless_panel_has_a_frame(cx: &mut TestAppContext) {
    let (setup, cx) = open_corners("topLeft", "300", cx);
    for broken in ["oops(", "class A { render() { while (true) {} } }"] {
        // The second can only be found by drawing it.
        let code = match broken {
            "oops(" => format!("oops({BOX}"),
            _ => write_box("300").replace("return h_flex()", "return oops()"),
        };
        setup.write_mod("asks", &code);
        setup.ask_for_problems(cx);
        choose_menu_item("Mods", "Asks", cx);
        let problem = bounds_of("mod-problems", cx);
        let panel = bounds_of("floating panel", cx);
        assert!(panel.contains(&problem.center()) && problem.size.height > px(20.));
        assert_eq!(panel.size.width, px(440.));
        let close = bounds_of("close floating panel", cx).center();
        click(close, cx);
        assert!(!is_floating_panel_open(cx));
    }
    setup.write_mod("asks", &write_box("300"));
    assert_eq!(setup.ask_for_problems(cx).1, 0);
    choose_menu_item("Mods", "Asks", cx);
    assert!(cx.debug_bounds("close floating panel").is_none());
}

#[gpui::test]
fn an_invisible_edge_around_a_frameless_mod_is_a_warning(cx: &mut TestAppContext) {
    let (setup, cx) = open_corners("topLeft", "300", cx);
    let warning = "asks: the outermost element that render() returns has no background";
    choose_menu_item("Mods", "Asks", cx);
    let (text, _) = setup.ask_for_problems(cx);
    assert!(!text.contains(warning), "{text}");
    let code = write_box("300")
        .replace("return h_flex()", "return div().p(50).child(h_flex()")
        .replace("\"1/12\"));", "\"1/12\")));");
    setup.write_mod("asks", &code);
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert!(text.contains(warning) && exit_code == 0, "{text}");
    // It is still known once the panel has closed.
    press_keys("escape", cx);
    assert!(setup.ask_for_problems(cx).0.contains(warning));
    setup.write_mod("asks", &write_box("300"));
    assert!(!setup.ask_for_problems(cx).0.contains(warning));
}

/// The mouse leaves the list of tabs for the list of downloads, and neither goes.
#[gpui::test]
fn the_downloads_of_vertical_tabs_open_beside_a_peeking_list_of_tabs(cx: &mut TestAppContext) {
    const TABS: &str = "panel vertical-tabs";
    const DOWNLOADS: &str = "floating panel";
    let (setup, cx) = open_vertical_tabs(cx);
    cx.update(|window, _| window.activate_window());
    let hover = |at, cx: &mut VisualTestContext| {
        cx.simulate_mouse_move(at, None, Modifiers::default());
        cx.run_until_parked();
    };
    let tabs = bounds_of(TABS, cx);
    let button = tabs.bottom_right() - point(px(24.), px(22.));
    let on_page = bounds_of("pages", cx).center();
    click(button, cx);
    let downloads = bounds_of(DOWNLOADS, cx);
    press_keys("escape", cx);

    hover(on_page, cx);
    press_keys("cmd-s", cx);
    watch_for(1000, cx);
    assert!(cx.debug_bounds(TABS).is_none());
    hover(point(px(2.), px(300.)), cx);
    watch_for(224, cx);
    click(button, cx);
    hover(downloads.center(), cx);
    watch_for(1000, cx);
    assert_eq!(bounds_of(TABS, cx), tabs);
    // Beside the list, which is over the frame before the page now.
    let beside_list = bounds_of(DOWNLOADS, cx);
    assert_eq!(beside_list.size, downloads.size);
    assert_eq!(beside_list.top(), downloads.top());

    hover(on_page, cx);
    click(on_page, cx);
    assert!(!is_floating_panel_open(cx));
    watch_for(256, cx);
    assert_eq!(bounds_of(TABS, cx), tabs);
    watch_for(256, cx);
    assert!(cx.debug_bounds(TABS).is_none());
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

/// The address field of the template vertical-tabs is in its list of tabs.
#[gpui::test]
fn typing_in_the_list_of_tabs_holds_it_until_you_click_a_blank_part(cx: &mut TestAppContext) {
    const TABS: &str = "panel vertical-tabs";
    let (setup, cx) = open_vertical_tabs(cx);
    cx.update(|window, _| window.activate_window());
    let hover = |at, cx: &mut VisualTestContext| {
        cx.simulate_mouse_move(at, None, Modifiers::default());
        cx.run_until_parked();
    };
    let is_typing =
        |cx: &mut VisualTestContext| cx.update(|window, _| is_text_field_focused(window));
    let tabs = bounds_of(TABS, cx);
    let on_page = bounds_of("pages", cx).center();
    hover(on_page, cx);
    press_keys("cmd-s", cx);
    watch_for(1000, cx);
    hover(point(px(2.), px(300.)), cx);
    watch_for(224, cx);

    click(point(tabs.center().x, px(62.)), cx);
    cx.simulate_input("unfinished");
    assert!(is_typing(cx));
    hover(on_page, cx);
    watch_for(1000, cx);
    assert_eq!(bounds_of(TABS, cx), tabs);
    // Not with the left button, because that drags the window, which GPUI can't do in tests.
    right_click(point(tabs.center().x, tabs.bottom() - px(100.)), cx);
    assert!(!is_typing(cx));
    hover(on_page, cx);
    watch_for(512, cx);
    assert!(cx.debug_bounds(TABS).is_none());
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

/// Its panel is 200 wide. A card shows on hover, and a click at the top opens a `Popup` that has
/// no rule for the keyboard. Both reach far outside the panel.
const OPENS_POPOVERS: &str = r#"import { View, div } from "gpui-kit";
import { HoverCard, Popup } from "gpui-base";
const large = (name) => div().id(name).w(500).h(150);
export default class Mine extends View {
  render(cx) {
    return div().size_full()
      .child(Popup.new("popup", div().id("button").w(200).h(100).on_click((event, cx) => {
        this.isOpen = !this.isOpen;
        cx.notify();
      })).when(this.isOpen, (popup) => popup.content(large("popup"))))
      .child(HoverCard.new("card").anchor("top_left")
        .trigger(div().w(200).h(100)).content(large("card")));
  }
}"#;

#[gpui::test]
fn a_peeking_panel_stays_while_one_of_its_popovers_is_open(cx: &mut TestAppContext) {
    const PANEL: &str = "panel mine";
    let layout = r#"{ "row": [
        { "mod": "mine", "size": 200, "hidden": true, "autoShowOnHoverIfHidden": true },
        { "pages": true }
    ] }"#;
    let (setup, cx) = open_with(Some(layout), &[("mine", OPENS_POPOVERS)], cx);
    cx.update(|window, _| window.activate_window());
    let hover = |x: f32, y: f32, cx: &mut VisualTestContext| {
        cx.simulate_mouse_move(point(px(x), px(y)), None, Modifiers::default());
        cx.run_until_parked();
    };
    let peek = |cx: &mut VisualTestContext| {
        hover(900., 500., cx);
        hover(2., 400., cx);
        watch_for(224, cx);
        assert_eq!(bounds_of(PANEL, cx).left(), px(0.));
    };
    let goes_after_a_moment = |cx: &mut VisualTestContext| {
        watch_for(256, cx);
        assert_eq!(bounds_of(PANEL, cx).left(), px(0.));
        watch_for(256, cx);
        assert!(cx.debug_bounds(PANEL).is_none());
    };

    peek(cx);
    hover(100., 150., cx);
    watch_for(700, cx);
    hover(400., 280., cx);
    watch_for(2000, cx);
    assert_eq!(bounds_of(PANEL, cx).left(), px(0.));
    // Its own wait, and then that of the panel.
    hover(900., 500., cx);
    watch_for(304, cx);
    goes_after_a_moment(cx);

    // This one stays open wherever the mouse is, and also in the background.
    peek(cx);
    click(point(px(100.), px(50.)), cx);
    watch_for(32, cx);
    hover(900., 500., cx);
    watch_for(1000, cx);
    cx.deactivate_window();
    watch_for(1000, cx);
    assert_eq!(bounds_of(PANEL, cx).left(), px(0.));
    // A new version of the mod has none open. Then the panel goes at once there.
    setup.write_mod("mine", &OPENS_POPOVERS.replace("isOpen", "isOpened"));
    wait_until_saves_are_noticed(cx);
    watch_for(176, cx);
    assert!(cx.debug_bounds(PANEL).is_none());
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}
