//! Menu items and floating panels, from `layout.json` to the browser and mods. Like the
//! tests beside this, these go all the way round, with only the web engine faked.

use super::tests::*;
use gpui::{Action, Modifiers, OwnedMenuItem, TestAppContext, VisualTestContext, point, px};

/// The name of each menu, and the title of each item with whether it can be chosen. A line
/// is "-".
pub(super) fn read_menus(cx: &mut VisualTestContext) -> Vec<(String, Vec<(String, bool)>)> {
    let menus = cx.update(|_, cx| cx.get_menus()).unwrap().into_iter();
    let describe = |item: &OwnedMenuItem| match item {
        OwnedMenuItem::Action { name, disabled, .. } => (name.clone(), !disabled),
        _ => ("-".into(), false),
    };
    menus
        .map(|menu| {
            let items = menu.items.iter().map(describe).collect();
            (menu.name.to_string(), items)
        })
        .collect()
}

fn find_in_menu(menu: &str, title: &str, cx: &mut VisualTestContext) -> Option<Box<dyn Action>> {
    let menus = cx.update(|_, cx| cx.get_menus()).unwrap();
    let menu = menus.into_iter().find(|it| it.name == menu)?;
    menu.items.into_iter().find_map(|item| match item {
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
        ("change-browse", items(&["Quit change-browse"])),
        ("Edit", items(&["Cut", "Copy", "Paste", "Select All"])),
        (
            "Tabs",
            items(&["New Tab", "Close Tab", "Reopen Closed Tab"]),
        ),
        (
            "Mods",
            items(&["Show All Mods…", "-", "Restart Without Your Mods"]),
        ),
    ];
    assert_eq!(read_menus(cx), expected.map(|(name, it)| (name.into(), it)));
    for (title, tabs) in [("New Tab", 2), ("Close Tab", 1), ("Reopen Closed Tab", 2)] {
        assert!(can_choose("Tabs", title, cx));
        choose_menu_item("Tabs", title, cx);
        assert_eq!(setup.web.open_tabs().len(), tabs, "{title}");
    }
    choose_menu_item("Mods", "Show All Mods…", cx);
    assert!(is_floating_panel_open(cx));
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

#[gpui::test]
fn without_items_only_the_fixed_ones_are_there(cx: &mut TestAppContext) {
    let (_setup, cx) = open_with(Some(r#"{ "pages": true }"#), &[], cx);
    let menus = read_menus(cx);
    let names: Vec<_> = menus.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["change-browse", "Edit", "Mods"]);
    assert_eq!(menus[2].1, [("Restart Without Your Mods".into(), true)]);
}

#[gpui::test]
fn with_your_files_ignored_the_menus_are_the_shipped_ones(cx: &mut TestAppContext) {
    let folder = crate::temporary_folder::TemporaryFolder::new();
    folder.write("setup/layout.json", FLOATING_FIELD);
    folder.write(IGNORE_YOUR_FILES, "");
    let (_setup, cx) = open_in(folder, cx);
    let expected = [
        ("Show All Mods…".into(), true),
        ("-".into(), false),
        ("Restart With Your Mods".into(), true),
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
        "setup/layout.json: the menu item \"Hello\": there is no mod \"mine\"",
        "the menu item \"Needs\": tab-opener.openTypedText must be told something.",
        "the menu item \"Float\": \"vertical-tabs\" can't float yet. Add { \"mod\": \"vertical-tabs\"",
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
    let expected = "The menu item \"Hello\" failed: mine.hello() failed: ";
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
    setup.folder.write("setup/layout.json", &wrong);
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
    setup.folder.write("setup/layout.json", &only_field);
    assert_eq!(setup.ask_for_problems(cx).1, 0);
    assert!(is_floating_panel_open(cx));
    let without = r#"{ "row": [{ "mod": "vertical-tabs", "size": 240 }, { "pages": true }] }"#;
    setup.folder.write("setup/layout.json", without);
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
