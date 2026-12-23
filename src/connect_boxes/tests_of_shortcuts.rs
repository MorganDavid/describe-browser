//! What keys do, from `shortcuts.json` to the browser and mods. Like the tests beside
//! this, these go all the way round, with only the web engine faked.

use super::{tests::*, tests_of_floating_panels::*, tests_of_test_config::color_at};
use crate::{tabs::TabId, temporary_folder::TemporaryFolder};
use gpui::{Modifiers, NavigationDirection, Rgba, TestAppContext, VisualTestContext, point, px};

const CMD_T_OPENS_A_BOX: &str = r#"{ "cmd-t": "search-box.openFloatingPanel" }"#;

/// Opens with your `shortcuts.json`, the usual layout of tests and these mods of yours: the
/// kind, name and code of each.
fn open_with_shortcuts<'a>(
    shortcuts: &str,
    mods: &[(&str, &str, &str)],
    cx: &'a mut TestAppContext,
) -> (Setup, &'a mut VisualTestContext) {
    let folder = TemporaryFolder::new();
    folder.write("setup/configs/test/shortcuts.json", shortcuts);
    for (kind, name, code) in mods {
        write_mod_of_kind(&folder, kind, name, code);
    }
    open_in(folder, cx)
}

fn save_shortcuts(setup: &Setup, shortcuts: &str, cx: &mut VisualTestContext) -> String {
    setup
        .folder
        .write("setup/configs/test/shortcuts.json", shortcuts);
    setup.ask_for_problems(cx).0
}

#[track_caller]
fn assert_has(text: &str, expected: &str) {
    assert!(text.contains(expected), "{expected}: {text}");
}

/// What mods have said with `console.log` since the last time.
fn take_said(setup: &Setup) -> Vec<String> {
    let said = setup.take_problems().into_iter();
    said.filter_map(|said| Some(said.split_once(" info: ")?.1.to_string()))
        .collect()
}

/// A view mod that offers these actions.
fn view_with(actions: &str) -> String {
    format!(
        r#"import {{ View, div }} from "gpui-kit";
export default class Mine extends View {{
  actions = {{ {actions} }};
  init() {{ this.count = 0; }}
  render() {{ return div().id("area").size_full().child(`${{this.count}}`); }}
}}"#
    )
}

#[gpui::test]
fn the_shipped_shortcuts_of_the_browser_work(cx: &mut TestAppContext) {
    let (setup, cx) = open_with_shortcuts(CMD_N_OPENS_A_TAB, &[], cx);
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 0, "{text}");
    let tab = setup.web.open_tabs()[0];
    press_keys("cmd-[ cmd-] cmd-r", cx);
    assert_eq!(setup.web.calls(tab)[1..], ["back", "forward", "reload"]);

    // Without a tab, these do nothing.
    press_keys("cmd-w cmd-w cmd-r cmd-[ ctrl-tab", cx);
    assert!(setup.web.open_tabs().is_empty());
    press_keys("cmd-shift-t", cx);
    assert_eq!(setup.web.open_tabs().len(), 1);
    press_keys("cmd-n", cx);
    assert_eq!(setup.web.open_tabs().len(), 2);
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

#[gpui::test]
fn cmd_t_asks_what_to_open(cx: &mut TestAppContext) {
    let (setup, cx) = open_with_shortcuts(CMD_T_OPENS_A_BOX, &[], cx);
    for (typed, expected) in [
        ("typed.example/page", "load https://typed.example/page"),
        ("two words", "load https://duckduckgo.com/?q=two%20words"),
    ] {
        let before = setup.web.open_tabs().len();
        press_keys("cmd-t", cx);
        // Nothing opens until there is something to open.
        press_keys("enter space enter", cx);
        assert!(is_floating_panel_open(cx));
        assert_eq!(setup.web.open_tabs().len(), before);
        cx.simulate_input(typed);
        press_keys("enter", cx);
        assert!(!is_floating_panel_open(cx));
        assert_eq!(setup.web.open_tabs().len(), before + 1);
        assert_eq!(address_of_newest_tab(&setup), expected);
        let newest = setup.web.open_tabs().pop();
        assert_eq!(setup.find_shown_tab(cx), newest);
    }
    // Escape opens nothing.
    let before = setup.web.open_tabs().len();
    press_keys("cmd-t", cx);
    cx.simulate_input("never.example");
    press_keys("escape", cx);
    assert_eq!(setup.web.open_tabs().len(), before);
    assert_eq!(setup.ask_for_problems(cx).1, 0);

    // Your layout has only what is in it, so without the box this says what to add.
    setup
        .folder
        .write("setup/configs/test/layout.json", r#"{ "pages": true }"#);
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 1);
    assert_has(&text, "\"cmd-t\": \"search-box\" can't float yet. Add {");
}

#[gpui::test]
fn shortcuts_work_without_an_area_for_pages(cx: &mut TestAppContext) {
    for layout in [
        r#"{ "mod": "vertical-tabs" }"#,
        r#"{ "row": [{ "mod": "vertical-tabs" }, { "pages": true, "hidden": true }] }"#,
    ] {
        let mut cx = cx.new_app();
        let (setup, cx) = open_with(Some(layout), &[], &mut cx);
        press_keys("cmd-n", cx);
        assert_eq!(setup.web.open_tabs().len(), 2);
        press_keys("cmd-w cmd-w cmd-n", cx);
        assert_eq!(setup.web.open_tabs().len(), 1);
    }
}

#[gpui::test]
fn shortcuts_win_while_you_type(cx: &mut TestAppContext) {
    let (setup, cx) = open_with_shortcuts(CMD_N_OPENS_A_TAB, &[], cx);
    let tab = setup.web.open_tabs()[0];
    press_keys("cmd-l", cx);
    cx.simulate_input("half an addr");
    // A text field would move the line with this.
    press_keys("cmd-[", cx);
    assert_eq!(setup.web.calls(tab).last().unwrap(), "back");
}

#[gpui::test]
fn enter_in_the_address_bar_loads_a_page_once(cx: &mut TestAppContext) {
    let (setup, cx) = open_with_shortcuts(CMD_N_OPENS_A_TAB, &[], cx);
    let tab = setup.web.open_tabs()[0];
    press_keys("cmd-l", cx);
    cx.simulate_input("typed.example");
    press_keys("enter", cx);
    assert_eq!(setup.web.calls(tab)[1..], ["load https://typed.example"]);
}

#[gpui::test]
fn the_side_buttons_of_the_mouse_are_like_keys(cx: &mut TestAppContext) {
    use NavigationDirection::{Back, Forward};
    let (setup, cx) = open_with_shortcuts(CMD_T_OPENS_A_BOX, &[], cx);
    let tab = setup.web.open_tabs()[0];
    let on_page = point(px(700.), px(400.));
    let none = Modifiers::default();
    press_side_button(Back, on_page, none, cx);
    press_side_button(Forward, on_page, none, cx);
    // The press is for the page, because no shortcut has a key held down.
    press_side_button(Back, on_page, Modifiers::command(), cx);
    // Also while a box over the page has the keyboard.
    press_keys("cmd-t", cx);
    press_side_button(Back, on_page, none, cx);
    assert!(is_floating_panel_open(cx));
    assert_eq!(setup.web.calls(tab)[1..], ["back", "forward", "back"]);
    press_keys("escape", cx);

    let yours = r#"{ "mouse-back": null, "mouse-forward": "browser.reloadPage" }"#;
    let text = save_shortcuts(&setup, yours, cx);
    assert!(!text.contains("shortcuts.json: "), "{text}");
    press_side_button(Back, on_page, none, cx);
    press_side_button(Forward, on_page, none, cx);
    assert_eq!(setup.web.calls(tab)[4..], ["reload"]);
}

#[gpui::test]
fn an_action_can_be_told_something(cx: &mut TestAppContext) {
    let (setup, cx) = open_with_shortcuts(
        r#"{ "cmd-1": { "action": "tab-opener.openTypedText", "arguments": { "text": "github.com" } },
             "cmd-2": "tab-opener.openTypedText",
             "cmd-3": "history.forget" }"#,
        &[],
        cx,
    );
    press_keys("cmd-1", cx);
    assert_eq!(address_of_newest_tab(&setup), "load https://github.com");
    let (text, _) = setup.ask_for_problems(cx);
    assert_has(
        &text,
        "\"cmd-2\": tab-opener.openTypedText must be told something.",
    );
    // Everything it can be told has a default.
    assert!(!text.contains("cmd-3"), "{text}");
}

#[gpui::test]
fn a_wrong_line_leaves_the_shipped_one(cx: &mut TestAppContext) {
    let (setup, cx) = open_with_shortcuts(
        r#"{ "cmd-f": "tab-opener.nothing", "cmd-r": "nobody.reload", "cmd-w": "hide.it",
             "cmd-[": "browser.quit", "cmd-]": 5, "cmd-1": "browser.reloadPage" }"#,
        &[],
        cx,
    );
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 1);
    for expected in [
        "\"cmd-f\": the mod \"tab-opener\" has no action \"nothing\". It has: openNewTab",
        "\"cmd-r\": there is no mod \"nobody\". Installed: address-bar, ",
        "\"cmd-[\": the browser has no action \"quit\". It has: closeShownTab, goBack,",
        "\"cmd-]\": write an action",
    ] {
        assert_has(&text, expected);
    }
    let tab = setup.web.open_tabs()[0];
    press_keys("cmd-[ cmd-] cmd-r cmd-1", cx);
    let expected = ["back", "forward", "reload", "reload"];
    assert_eq!(setup.web.calls(tab)[1..], expected);
    press_keys("cmd-f", cx);
    assert!(is_floating_panel_open(cx));
    press_keys("escape cmd-w", cx);
    assert!(setup.web.open_tabs().is_empty());
}

#[gpui::test]
fn a_file_that_is_not_json_changes_nothing(cx: &mut TestAppContext) {
    let (setup, cx) = open_with_shortcuts("broken", &[], cx);
    let (text, _) = setup.ask_for_problems(cx);
    assert_has(
        &text,
        "setup/configs/test/shortcuts.json: expected value at line 1",
    );
    assert_has(
        &text,
        "The default shortcuts are active until this is fixed.",
    );
    press_keys("cmd-w", cx);
    assert!(setup.web.open_tabs().is_empty());

    let text = save_shortcuts(&setup, r#"{ "cmd-1": "tab-opener.openNewTab" }"#, cx);
    assert!(!text.contains("shortcuts.json: "), "{text}");
    let text = save_shortcuts(&setup, r#"{ "cmd-1": "#, cx);
    assert_has(&text, "Your previous shortcuts stay active");
    press_keys("cmd-1 cmd-1 cmd-w", cx);
    assert_eq!(setup.web.open_tabs().len(), 1);
}

#[gpui::test]
fn actions_are_checked_again_when_a_mod_changes(cx: &mut TestAppContext) {
    let shortcuts = r#"{ "cmd-1": "mine.hello" }"#;
    let (setup, cx) = open_with_shortcuts(shortcuts, &[], cx);
    let (text, _) = setup.ask_for_problems(cx);
    assert_has(&text, "\"cmd-1\": there is no mod \"mine\"");

    let hello = "export default { actions: { hello() { console.log('hello'); } } };";
    write_mod_of_kind(&setup.folder, "data", "mine", hello);
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 0, "{text}");
    press_keys("cmd-1", cx);
    assert_eq!(take_said(&setup), ["hello"]);

    write_mod_of_kind(&setup.folder, "data", "mine", "export default {};");
    let (text, _) = setup.ask_for_problems(cx);
    assert_has(
        &text,
        "\"cmd-1\": the mod \"mine\" has no action \"hello\". It has: none",
    );
}

#[gpui::test]
fn a_failing_action_is_told_until_it_works(cx: &mut TestAppContext) {
    let code = "let times = 0;
export default { actions: { twice() { if (++times < 3) throw new Error(`no ${times}`); } } };";
    let shortcuts = r#"{ "cmd-1": "mine.twice" }"#;
    let (setup, cx) = open_with_shortcuts(shortcuts, &[("data", "mine", code)], cx);
    for times in 1..3 {
        press_keys("cmd-1", cx);
        assert!(cx.debug_bounds("shortcuts-problems").is_some());
        let (text, _) = setup.ask_for_problems(cx);
        assert_has(&text, "Shortcut cmd-1 failed: mine.twice() failed: ");
        assert_has(&text, &format!("no {times}"));
        assert_eq!(text.matches("Shortcut cmd-1").count(), 1, "{text}");
    }
    press_keys("cmd-1", cx);
    assert_eq!(setup.ask_for_problems(cx).1, 0);
    assert!(cx.debug_bounds("shortcuts-problems").is_none());
}

#[gpui::test]
fn a_failure_goes_away_with_its_action(cx: &mut TestAppContext) {
    let code = "export default { actions: { fail() { throw new Error('oh no'); } } };";
    let shortcuts = r#"{ "cmd-1": "mine.fail" }"#;
    let (setup, cx) = open_with_shortcuts(shortcuts, &[("data", "mine", code)], cx);
    press_keys("cmd-1", cx);
    assert_has(&setup.ask_for_problems(cx).0, "Shortcut cmd-1 failed");
    write_mod_of_kind(&setup.folder, "data", "mine", "export default {};");
    let (text, _) = setup.ask_for_problems(cx);
    assert!(!text.contains("Shortcut cmd-1 failed"), "{text}");
    assert_has(&text, "has no action \"fail\"");
}

#[gpui::test]
fn an_action_that_never_ends_does_not_stop_other_shortcuts(cx: &mut TestAppContext) {
    let code = "export default { actions: { wait: () => new Promise(() => {}) } };";
    let shortcuts = r#"{ "cmd-1": "mine.wait", "cmd-n": "tab-opener.openNewTab" }"#;
    let (setup, cx) = open_with_shortcuts(shortcuts, &[("data", "mine", code)], cx);
    press_keys("cmd-1 cmd-1 cmd-n", cx);
    assert_eq!(setup.web.open_tabs().len(), 2);
    press_keys("cmd-w", cx);
    assert_eq!(setup.web.open_tabs().len(), 1);
}

#[gpui::test]
fn no_mod_can_have_the_name_of_the_browser(cx: &mut TestAppContext) {
    let code = "export default { actions: { reloadPage() {} } };";
    let (setup, cx) = open_with_shortcuts("{}", &[("data", "browser", code)], cx);
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 1);
    assert_has(&text, "no mod can be called \"browser\"");
    assert!(setup.find_shown_tab(cx).is_some());
}

#[gpui::test]
fn a_view_mod_of_yours_can_have_shortcuts(cx: &mut TestAppContext) {
    let actions = r#"
        count: async ({ by = 1 } = {}) => {
          await null;
          this.count += by;
          console.log(this.count);
        },
        add: ({ by }) => {},
        fail: () => { throw new Error("oh no"); }"#;
    let shortcuts = r#"{ "cmd-1": "vertical-tabs.count",
        "cmd-2": { "action": "vertical-tabs.count", "arguments": { "by": 5 } },
        "cmd-3": "vertical-tabs.fail", "cmd-4": "vertical-tabs.add",
        "cmd-5": "vertical-tabs.cuont" }"#;
    let view = view_with(actions);
    let (setup, cx) = open_with_shortcuts(shortcuts, &[("view", "vertical-tabs", &view)], cx);
    press_keys("cmd-1 cmd-2 cmd-1", cx);
    assert_eq!(take_said(&setup), ["1", "6", "7"]);
    press_keys("cmd-3", cx);
    let (text, _) = setup.ask_for_problems(cx);
    for expected in [
        "Shortcut cmd-3 failed: vertical-tabs.fail failed: oh no",
        // Your file, and not the copy that runs.
        "setup/configs/test/mods/vertical-tabs/main.js:10",
        "\"cmd-4\": vertical-tabs.add must be told something.",
        "\"cmd-5\": the mod \"vertical-tabs\" has no action \"cuont\". It has: count, add, fail",
    ] {
        assert_has(&text, expected);
    }
    assert!(!text.contains("describe-browser-mods-"), "{text}");
}

#[gpui::test]
fn only_the_version_on_screen_is_asked(cx: &mut TestAppContext) {
    let version = |name: &str| view_with(&format!("say: () => console.log('{name}')"));
    let shortcuts = r#"{ "cmd-1": "vertical-tabs.say" }"#;
    let view = version("first");
    let (setup, cx) = open_with_shortcuts(shortcuts, &[("view", "vertical-tabs", &view)], cx);
    press_keys("cmd-1", cx);
    assert_eq!(take_said(&setup), ["first"]);

    setup.write_mod("vertical-tabs", &version("second"));
    setup.ask_for_problems(cx);
    press_keys("cmd-1 cmd-1", cx);
    assert_eq!(take_said(&setup), ["second", "second"]);

    // One that can't be drawn never takes over.
    let broken = version("third").replace("return div()", "return oh_no()");
    setup.write_mod("vertical-tabs", &broken);
    setup.ask_for_problems(cx);
    take_said(&setup);
    press_keys("cmd-1", cx);
    assert_eq!(take_said(&setup), ["second"]);
}

#[gpui::test]
fn a_view_that_is_not_on_screen_is_explained(cx: &mut TestAppContext) {
    let closed = r#"{ "pages": true, "floating": [{ "mod": "address-bar", "frameless": true }] }"#;
    let nowhere = r#"{ "pages": true }"#;
    for (layout, exit_code, expected) in [
        // It may come on screen later, so this isn't a mistake.
        (
            closed,
            0,
            "cmd-l was pressed, but \"address-bar\" isn't on screen, so nothing happened",
        ),
        (
            nowhere,
            1,
            "Shortcut cmd-l failed: address-bar.focusAddressField can't run, because \
             \"address-bar\" isn't on screen. Add it to layout.json",
        ),
    ] {
        let mut cx = cx.new_app();
        let (setup, cx) = open_with(Some(layout), &[], &mut cx);
        assert_eq!(setup.ask_for_problems(cx).1, 0);
        press_keys("cmd-l", cx);
        let (text, found_exit_code) = setup.ask_for_problems(cx);
        assert_has(&text, expected);
        assert_eq!(found_exit_code, exit_code, "{text}");
    }
}

#[gpui::test]
fn a_hidden_view_keeps_its_state_and_its_actions_show_it(cx: &mut TestAppContext) {
    let view = view_with("add: () => { this.count += 1; console.log(`${this.count}`); }");
    let layout = r#"{
        "row": [{ "mod": "mine", "size": 200, "hidden": true }, { "pages": true }],
        "floating": [{ "mod": "floats", "frameless": true }]
    }"#;
    let folder = TemporaryFolder::new();
    write_mod_in(&folder, "mine", &view);
    write_mod_in(&folder, "floats", &view);
    folder.write("setup/configs/test/layout.json", layout);
    let shortcuts = r#"{ "cmd-t": null, "cmd-f": null, "cmd-shift-j": null, "cmd-1": "mine.add",
        "cmd-2": "mine.showOrHidePanel" }"#;
    folder.write("setup/configs/test/shortcuts.json", shortcuts);
    let (setup, cx) = open_in(folder, cx);
    let is_on_screen = |cx: &mut VisualTestContext| cx.debug_bounds("panel mine").is_some();
    assert_eq!(setup.ask_for_problems(cx).1, 0);
    assert!(!is_on_screen(cx));
    press_keys("cmd-1", cx);
    assert!(is_on_screen(cx));
    press_keys("cmd-2", cx);
    assert!(!is_on_screen(cx));
    press_keys("cmd-2", cx);
    assert!(is_on_screen(cx));
    press_keys("cmd-1", cx);
    assert_eq!(take_said(&setup), ["1", "2"]);

    // Not for a mod that only floats, and the mod can't have one of its own.
    setup.write_mod("mine", &view_with("showOrHidePanel: () => {}"));
    let wrong = r#"{ "cmd-t": null, "cmd-f": null, "cmd-shift-j": null,
        "cmd-2": "floats.showOrHidePanel" }"#;
    let text = save_shortcuts(&setup, wrong, cx);
    assert_has(&text, "\"cmd-2\": \"floats\" only floats");
    assert_has(&text, "its action \"showOrHidePanel\" never runs");
}

#[gpui::test]
fn of_two_panels_the_first_is_asked_and_drawn_again(cx: &mut TestAppContext) {
    let view = r##"import { View, div } from "gpui-kit";
export default class Mine extends View {
  actions = { paint: () => { this.color = "#ff0000"; } };
  init() { this.color = "#0000ff"; }
  render() { return div().id("area").size_full().bg(this.color); }
}"##;
    let layout = r#"{ "row": [
        { "mod": "mine", "id": "hidden", "hidden": true },
        { "mod": "mine", "id": "first" }, { "mod": "mine", "id": "second" }, { "pages": true }
    ] }"#;
    let folder = TemporaryFolder::new();
    write_mod_in(&folder, "mine", view);
    folder.write("setup/configs/test/layout.json", layout);
    folder.write(
        "setup/configs/test/shortcuts.json",
        r#"{ "cmd-1": "mine.paint" }"#,
    );
    let (_setup, cx) = open_in(folder, cx);
    press_keys("cmd-1", cx);
    let is_red = |panel, cx: &mut VisualTestContext| {
        let color = Rgba::from(color_at(panel, 20., 200., cx));
        color.r > 0.9 && color.b < 0.1
    };
    assert!(is_red("panel first", cx));
    assert!(!is_red("panel second", cx));
}

#[gpui::test]
fn wrong_actions_of_a_view_are_refused(cx: &mut TestAppContext) {
    let view = view_with("say: 5");
    let (setup, cx) = open_with_shortcuts("{}", &[("view", "vertical-tabs", &view)], cx);
    let (text, _) = setup.ask_for_problems(cx);
    assert_has(&text, "\"say\" in \"actions\" must be a function");
}

/// A data mod that says which of its actions ran.
const SAYS_WHAT_RAN: &str = "export default { actions: {
  press() { console.log('press'); },
  back() { console.log('back'); },
  chosen() { console.log('chosen'); },
  up() { console.log('up'); },
} };";

/// A shortcut for each way that keys can be let go.
const LINES_THAT_WAIT_FOR_RELEASE: &str = r#"{
  "ctrl-tab": { "action": "mine.press", "whenModifiersAreReleased": "mine.chosen" },
  "ctrl-shift-tab": { "action": "mine.back", "whenModifiersAreReleased": "mine.chosen" },
  "cmd-1": { "action": "mine.press", "whenKeyIsReleased": "mine.up" },
  "cmd-3": { "action": "mine.press", "whenKeyIsReleased": "mine.up",
             "whenModifiersAreReleased": "mine.chosen" },
  "cmd-2": "mine.press"
}"#;

fn open_with_lines_that_wait_for_release(
    cx: &mut TestAppContext,
) -> (Setup, &mut VisualTestContext) {
    let mods = [("data", "mine", SAYS_WHAT_RAN)];
    let (setup, cx) = open_with_shortcuts(LINES_THAT_WAIT_FOR_RELEASE, &mods, cx);
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 0, "{text}");
    take_said(&setup);
    (setup, cx)
}

/// Exactly as macOS tells it: holding a modifier is a change of those held, and a key that
/// is held down comes again, with `is_held`.
pub(super) fn hold_modifiers(held: Modifiers, cx: &mut VisualTestContext) {
    cx.simulate_modifiers_change(held);
    cx.run_until_parked();
}

pub(super) fn press_key_down(key: &'static str, is_held: bool, cx: &mut VisualTestContext) {
    let keystroke = gpui::Keystroke::parse(key).ok().unwrap();
    cx.simulate_event(gpui::KeyDownEvent {
        keystroke,
        is_held,
        prefer_character_input: false,
    });
    cx.run_until_parked();
}

pub(super) fn let_key_up(key: &'static str, cx: &mut VisualTestContext) {
    let keystroke = gpui::Keystroke::parse(key).ok().unwrap();
    cx.simulate_event(gpui::KeyUpEvent { keystroke });
    cx.run_until_parked();
}

pub(super) fn ctrl_and_shift() -> Modifiers {
    Modifiers {
        control: true,
        shift: true,
        ..Modifiers::default()
    }
}

#[gpui::test]
fn a_release_action_runs_once_after_every_repeat(cx: &mut TestAppContext) {
    let (setup, cx) = open_with_lines_that_wait_for_release(cx);
    hold_modifiers(Modifiers::control(), cx);
    press_key_down("ctrl-tab", false, cx);
    press_key_down("ctrl-tab", true, cx);
    press_key_down("ctrl-tab", true, cx);
    let_key_up("ctrl-tab", cx);
    assert_eq!(take_said(&setup), ["press", "press", "press"]);
    hold_modifiers(Modifiers::none(), cx);
    assert_eq!(take_said(&setup), ["chosen"]);
    // A second hold is a new one.
    hold_modifiers(Modifiers::control(), cx);
    press_keys("ctrl-tab", cx);
    hold_modifiers(Modifiers::none(), cx);
    assert_eq!(take_said(&setup), ["press", "chosen"]);
}

#[gpui::test]
fn letting_go_of_shift_alone_runs_nothing(cx: &mut TestAppContext) {
    let (setup, cx) = open_with_lines_that_wait_for_release(cx);
    hold_modifiers(Modifiers::control(), cx);
    press_keys("ctrl-tab", cx);
    hold_modifiers(ctrl_and_shift(), cx);
    press_keys("ctrl-shift-tab", cx);
    hold_modifiers(Modifiers::control(), cx);
    press_keys("ctrl-tab", cx);
    assert_eq!(take_said(&setup), ["press", "back", "press"]);
    // Both lines name the same action, so it runs once.
    hold_modifiers(Modifiers::none(), cx);
    assert_eq!(take_said(&setup), ["chosen"]);
}

#[gpui::test]
fn a_line_that_waits_for_its_key_skips_repeats(cx: &mut TestAppContext) {
    let (setup, cx) = open_with_lines_that_wait_for_release(cx);
    hold_modifiers(Modifiers::command(), cx);
    press_key_down("cmd-1", false, cx);
    press_key_down("cmd-1", true, cx);
    press_key_down("cmd-1", true, cx);
    assert_eq!(take_said(&setup), ["press"]);
    let_key_up("cmd-1", cx);
    assert_eq!(take_said(&setup), ["up"]);
    // Tapped again while Cmd stays held.
    press_key_down("cmd-1", false, cx);
    let_key_up("cmd-1", cx);
    assert_eq!(take_said(&setup), ["press", "up"]);
    hold_modifiers(Modifiers::none(), cx);
    assert!(take_said(&setup).is_empty());
}

#[gpui::test]
fn the_key_can_come_up_after_the_modifier(cx: &mut TestAppContext) {
    let (setup, cx) = open_with_lines_that_wait_for_release(cx);
    for key in ["cmd-1", "cmd-3"] {
        hold_modifiers(Modifiers::command(), cx);
        press_key_down(key, false, cx);
        hold_modifiers(Modifiers::none(), cx);
        let_key_up(key.strip_prefix("cmd-").unwrap(), cx);
        let expected = match key {
            "cmd-1" => vec!["press", "up"],
            _ => vec!["press", "chosen", "up"],
        };
        assert_eq!(take_said(&setup), expected, "{key}");
        // Nothing is left waiting.
        hold_modifiers(Modifiers::command(), cx);
        hold_modifiers(Modifiers::none(), cx);
        let_key_up(key, cx);
        assert!(take_said(&setup).is_empty(), "{key}");
    }
}

#[gpui::test]
fn losing_the_keyboard_ends_the_hold_once(cx: &mut TestAppContext) {
    let (setup, cx) = open_with_lines_that_wait_for_release(cx);
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    let ctrl_and_cmd = Modifiers {
        control: true,
        platform: true,
        ..Modifiers::default()
    };
    hold_modifiers(Modifiers::control(), cx);
    press_keys("ctrl-tab", cx);
    hold_modifiers(ctrl_and_cmd, cx);
    press_key_down("cmd-1", false, cx);
    assert_eq!(take_said(&setup), ["press", "press"]);
    cx.deactivate_window();
    cx.run_until_parked();
    let mut said = take_said(&setup);
    said.sort();
    assert_eq!(said, ["chosen", "up"]);
    // What comes back later finds nothing to end.
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    let_key_up("cmd-1", cx);
    hold_modifiers(Modifiers::none(), cx);
    assert!(take_said(&setup).is_empty());
}

#[gpui::test]
fn a_change_of_the_file_during_a_hold_keeps_what_it_runs(cx: &mut TestAppContext) {
    let (setup, cx) = open_with_lines_that_wait_for_release(cx);
    hold_modifiers(Modifiers::control(), cx);
    press_keys("ctrl-tab", cx);
    let text = save_shortcuts(&setup, r#"{ "ctrl-tab": "mine.back" }"#, cx);
    assert!(!text.contains("shortcuts.json: "), "{text}");
    press_keys("ctrl-tab", cx);
    assert_eq!(take_said(&setup), ["press", "back"]);
    hold_modifiers(Modifiers::none(), cx);
    assert_eq!(take_said(&setup), ["chosen"]);
    hold_modifiers(Modifiers::control(), cx);
    press_keys("ctrl-tab", cx);
    hold_modifiers(Modifiers::none(), cx);
    assert_eq!(take_said(&setup), ["back"]);
}

#[gpui::test]
fn a_plain_line_runs_on_every_tap_and_repeat(cx: &mut TestAppContext) {
    let (setup, cx) = open_with_lines_that_wait_for_release(cx);
    hold_modifiers(Modifiers::command(), cx);
    for _ in 0..3 {
        press_key_down("cmd-2", false, cx);
        let_key_up("cmd-2", cx);
    }
    press_key_down("cmd-2", false, cx);
    press_key_down("cmd-2", true, cx);
    hold_modifiers(Modifiers::none(), cx);
    assert_eq!(take_said(&setup), ["press"; 5]);
}

#[gpui::test]
fn release_actions_are_checked_like_the_others(cx: &mut TestAppContext) {
    let shortcuts = r#"{
        "ctrl-tab": { "action": "mine.press", "whenModifiersAreReleased": "mine.chosne" },
        "f5": { "action": "mine.press", "whenModifiersAreReleased": "mine.chosen" }
    }"#;
    let (setup, cx) = open_with_shortcuts(shortcuts, &[("data", "mine", SAYS_WHAT_RAN)], cx);
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 1);
    assert_has(
        &text,
        "\"ctrl-tab\": the mod \"mine\" has no action \"chosne\"",
    );
    assert_has(
        &text,
        "\"f5\": \"whenModifiersAreReleased\" needs a key with a modifier",
    );
}

#[gpui::test]
fn a_release_is_heard_while_you_type(cx: &mut TestAppContext) {
    let (setup, cx) = open_with_lines_that_wait_for_release(cx);
    press_keys("cmd-l", cx);
    cx.simulate_input("half an addr");
    hold_modifiers(Modifiers::control(), cx);
    press_keys("ctrl-tab", cx);
    hold_modifiers(Modifiers::command(), cx);
    press_key_down("cmd-1", false, cx);
    let_key_up("cmd-1", cx);
    hold_modifiers(Modifiers::none(), cx);
    assert_eq!(take_said(&setup), ["press", "chosen", "press", "up"]);
}

/// Opens a tab that was never on screen, and closes it.
const OPENS_AND_CLOSES_IN_THE_BACKGROUND: &str = r#"import { closeTab, getOpenTabs, openTab } from "core/tabs";
export default { actions: {
  openInBackground() { openTab("https://background.example/", { show: false, hiddenTabKind: "background" }); },
  closeTheOneInBackground() {
    for (const tab of getOpenTabs()) if (tab.hiddenTabKind === "background") closeTab(tab.id);
  },
} };"#;

const CTRL_TAB_IN_RECENTLY_VIEWED_ORDER: &str = r#"{
  "ctrl-tab": { "action": "tab-organizer.showNextRecentlyViewedTab",
                "whenModifiersAreReleased": "tab-organizer.stopGoingThroughRecentlyViewedTabs" },
  "ctrl-shift-tab": { "action": "tab-organizer.showPreviousRecentlyViewedTab",
                      "whenModifiersAreReleased": "tab-organizer.stopGoingThroughRecentlyViewedTabs" },
  "cmd-n": "tab-opener.openNewTab",
  "cmd-7": "helper.openInBackground",
  "ctrl-9": "helper.closeTheOneInBackground"
}"#;

/// So that each tab that comes on screen has a time of its own, in milliseconds.
pub(super) fn wait_a_moment() {
    std::thread::sleep(std::time::Duration::from_millis(5));
}

/// Holds Ctrl, presses these keys one after another, and lets go. Returns the tab on screen
/// after each press.
pub(super) fn hold_ctrl_and_press(
    keys: &[&str],
    setup: &Setup,
    cx: &mut VisualTestContext,
) -> Vec<Option<TabId>> {
    hold_modifiers(Modifiers::control(), cx);
    let mut shown_after_each_press = Vec::new();
    for key in keys {
        let held = match key.contains("shift") {
            true => ctrl_and_shift(),
            false => Modifiers::control(),
        };
        hold_modifiers(held, cx);
        wait_a_moment();
        press_keys(key, cx);
        shown_after_each_press.push(setup.find_shown_tab(cx));
    }
    let shown_before_letting_go = setup.find_shown_tab(cx);
    wait_a_moment();
    hold_modifiers(Modifiers::none(), cx);
    assert_eq!(
        setup.find_shown_tab(cx),
        shown_before_letting_go,
        "letting go"
    );
    shown_after_each_press
}

#[gpui::test]
fn tabs_are_chosen_in_the_order_you_viewed_them(cx: &mut TestAppContext) {
    let mods = [("data", "helper", OPENS_AND_CLOSES_IN_THE_BACKGROUND)];
    let (setup, cx) = open_with_shortcuts(CTRL_TAB_IN_RECENTLY_VIEWED_ORDER, &mods, cx);
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 0, "{text}");
    for _ in 0..3 {
        wait_a_moment();
        press_keys("cmd-n", cx);
    }
    let tabs = setup.web.open_tabs();
    assert_eq!(tabs.len(), 4);
    assert_eq!(setup.find_shown_tab(cx), Some(tabs[3]));

    // A quick tap goes to the one before, and back.
    hold_ctrl_and_press(&["ctrl-tab"], &setup, cx);
    assert_eq!(setup.find_shown_tab(cx), Some(tabs[2]));
    hold_ctrl_and_press(&["ctrl-tab"], &setup, cx);
    assert_eq!(setup.find_shown_tab(cx), Some(tabs[3]));
    // Further back, in the order they were viewed: 3, 2, 1, 0. Each press shows its tab.
    let shown = hold_ctrl_and_press(&["ctrl-tab", "ctrl-tab", "ctrl-tab"], &setup, cx);
    assert_eq!(shown, [Some(tabs[2]), Some(tabs[1]), Some(tabs[0])]);
    // Now 0, 3, 2, 1: the tabs it passed don't count as viewed. Shift goes the other way, and
    // after the first comes the last.
    let shown = hold_ctrl_and_press(
        &["ctrl-tab", "ctrl-shift-tab", "ctrl-shift-tab"],
        &setup,
        cx,
    );
    assert_eq!(shown, [Some(tabs[3]), Some(tabs[0]), Some(tabs[1])]);
    // Going round comes back to where it started.
    hold_ctrl_and_press(&["ctrl-tab"; 4], &setup, cx);
    assert_eq!(setup.find_shown_tab(cx), Some(tabs[1]));
}

#[gpui::test]
fn a_tab_never_viewed_comes_last_and_a_closed_one_is_skipped(cx: &mut TestAppContext) {
    let mods = [("data", "helper", OPENS_AND_CLOSES_IN_THE_BACKGROUND)];
    let (setup, cx) = open_with_shortcuts(CTRL_TAB_IN_RECENTLY_VIEWED_ORDER, &mods, cx);
    wait_a_moment();
    press_keys("cmd-n cmd-7", cx);
    let tabs = setup.web.open_tabs();
    assert_eq!(tabs.len(), 3);
    let is_in_background = |tab: &&TabId| {
        let calls = setup.web.calls(**tab);
        calls.iter().any(|call| call.contains("background.example"))
    };
    let background = *tabs.iter().find(is_in_background).unwrap();
    let others: Vec<_> = tabs
        .iter()
        .copied()
        .filter(|tab| *tab != background)
        .collect();
    // 1, 0, and last the one never viewed.
    assert_eq!(setup.find_shown_tab(cx), Some(others[1]));
    hold_ctrl_and_press(&["ctrl-shift-tab"], &setup, cx);
    assert_eq!(setup.find_shown_tab(cx), Some(background));
    wait_a_moment();
    hold_ctrl_and_press(&["ctrl-tab"], &setup, cx);
    assert_eq!(setup.find_shown_tab(cx), Some(others[1]));

    // Now 1, background, 0. Go to 0, and close the one in the background during the hold.
    hold_modifiers(Modifiers::control(), cx);
    press_keys("ctrl-tab ctrl-tab", cx);
    assert_eq!(setup.find_shown_tab(cx), Some(others[0]));
    press_keys("ctrl-9", cx);
    assert_eq!(setup.web.open_tabs().len(), 2);
    // Back from 0, past the closed one, to 1.
    hold_modifiers(ctrl_and_shift(), cx);
    press_keys("ctrl-shift-tab", cx);
    hold_modifiers(Modifiers::none(), cx);
    assert_eq!(setup.find_shown_tab(cx), Some(others[1]));
}
