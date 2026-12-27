//! Terminals in `layout.json`, all the way round, with Ghostty and shells faked. See
//! plans/39-terminals-plan.md.

use super::{
    tests::*, tests_of_floating_panels::choose_menu_item, tests_of_test_config::watch_for,
};
use crate::{temporary_folder::TemporaryFolder, terminals::test_utilities_for_terminals::FakeShell};
use gpui::{Focusable as _, TestAppContext, VisualTestContext};

/// The usual layout of tests, with a terminal at the right.
pub(super) const TERMINAL_AT_THE_RIGHT: &str = r#"{ "row": [
  { "mod": "vertical-tabs", "size": 240 },
  { "column": [{ "mod": "address-bar", "size": 44, "resizable": false }, { "pages": true }] },
  { "terminalId": "main", "size": 300 }
] }"#;

/// Gives the keyboard to the terminal, and shows or hides it.
pub(super) const SHORTCUTS_OF_TERMINALS: &str = r#"{
  "cmd-j": { "action": "terminal.giveKeyboard", "arguments": { "terminalId": "main" } },
  "cmd-k": { "action": "terminal.showOrHidePanel", "arguments": { "terminalId": "main" } },
  "cmd-n": "tab-opener.openNewTab",
  "cmd-f": null
}"#;
/// Cmd+F needs a box that these layouts don't have.
pub(super) const NO_SHORTCUTS: &str = r#"{ "cmd-f": null }"#;

pub(super) fn open_with_layout_and_shortcuts<'a>(
    layout: &str,
    shortcuts: &str,
    cx: &'a mut TestAppContext,
) -> (Setup, &'a mut VisualTestContext) {
    let folder = TemporaryFolder::new();
    folder.write("setup/configs/test/layout.json", layout);
    folder.write("setup/configs/test/shortcuts.json", shortcuts);
    open_in(folder, cx)
}

fn save_layout(setup: &Setup, layout: &str, cx: &mut VisualTestContext) {
    setup.folder.write("setup/configs/test/layout.json", layout);
    wait_until_saves_are_noticed(cx);
}

pub(super) fn is_shown(shell: &FakeShell, cx: &mut VisualTestContext) -> bool {
    cx.update(|_, cx| shell.read(cx).is_shown)
}

pub(super) fn has_keyboard(shell: &FakeShell, cx: &mut VisualTestContext) -> bool {
    cx.update(|window, cx| shell.state.read(cx).focus_handle(cx).is_focused(window))
}

#[gpui::test]
fn a_terminal_in_a_row_keeps_its_shell_while_the_layout_changes(cx: &mut TestAppContext) {
    let (setup, cx) = open_with_layout_and_shortcuts(TERMINAL_AT_THE_RIGHT, NO_SHORTCUTS, cx);
    assert_eq!(setup.ask_for_problems(cx).1, 0);
    assert_eq!(setup.terminals.count(), 1);
    let shell = setup.terminals.newest();
    assert!(is_shown(&shell, cx));
    let terminal = bounds_of("terminal main", cx);
    let pages = bounds_of("pages", cx);
    assert_eq!(f32::from(terminal.size.width), 300.);
    assert!(terminal.left() >= pages.right());

    // Moved to the left, and narrower: the same shell.
    save_layout(
        &setup,
        r#"{ "row": [{ "terminalId": "main", "size": 200, "min": 100 }, { "pages": true }] }"#,
        cx,
    );
    assert_eq!(setup.terminals.count(), 1);
    assert!(shell.is_kept());
    let terminal = bounds_of("terminal main", cx);
    assert_eq!(f32::from(terminal.left()), 0.);
    assert_eq!(f32::from(terminal.size.width), 200.);

    // Another ID is another terminal.
    save_layout(
        &setup,
        r#"{ "row": [{ "terminalId": "other" }, { "pages": true }] }"#,
        cx,
    );
    assert_eq!(setup.terminals.count(), 2);
    assert!(!shell.is_kept(), "the shell of \"main\" ended");
    save_layout(&setup, r#"{ "pages": true }"#, cx);
    assert_eq!(setup.terminals.count_kept(), 0);
    assert!(cx.debug_bounds("terminal other").is_none());
}

#[gpui::test]
fn a_hidden_terminal_keeps_its_shell_and_comes_with_its_actions(cx: &mut TestAppContext) {
    let hidden = TERMINAL_AT_THE_RIGHT.replace("\"size\": 300", "\"size\": 300, \"hidden\": true");
    let (setup, cx) = open_with_layout_and_shortcuts(&hidden, SHORTCUTS_OF_TERMINALS, cx);
    assert_eq!(setup.ask_for_problems(cx).1, 0);
    let shell = setup.terminals.newest();
    assert!(!is_shown(&shell, cx), "it starts hidden, and isn't drawn");
    assert!(cx.debug_bounds("terminal main").is_none());

    press_keys("cmd-j", cx);
    stop_motion(cx);
    assert!(is_shown(&shell, cx));
    assert!(has_keyboard(&shell, cx));
    assert!(cx.debug_bounds("terminal main").is_some());

    press_keys("cmd-k", cx);
    stop_motion(cx);
    assert!(!is_shown(&shell, cx));
    assert!(shell.is_kept(), "hidden isn't ended");
    assert!(cx.debug_bounds("terminal main").is_none());
    press_keys("cmd-k", cx);
    stop_motion(cx);
    assert!(is_shown(&shell, cx));
    assert!(has_keyboard(&shell, cx), "you show it to type into it");
    assert_eq!(setup.terminals.count(), 1);
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

#[gpui::test]
fn a_terminal_that_shows_at_its_edge_is_shown_while_it_slides_in(cx: &mut TestAppContext) {
    let hidden = TERMINAL_AT_THE_RIGHT.replace(
        "\"size\": 300",
        "\"size\": 300, \"hidden\": true, \"autoShowOnHoverIfHidden\": true",
    );
    let (setup, cx) = open_with_layout_and_shortcuts(&hidden, NO_SHORTCUTS, cx);
    assert_eq!(setup.ask_for_problems(cx).1, 0);
    let shell = setup.terminals.newest();
    assert!(!is_shown(&shell, cx));
    cx.update(|window, _| window.activate_window());
    let width = cx.update(|window, _| f32::from(window.viewport_size().width));
    let hover = |x: f32, cx: &mut VisualTestContext| {
        let at = gpui::point(gpui::px(x), gpui::px(400.));
        cx.simulate_mouse_move(at, None, gpui::Modifiers::default());
        cx.run_until_parked();
    };
    hover(400., cx);
    hover(width - 2., cx);
    watch_for(224, cx);
    assert!(is_shown(&shell, cx));
}

#[gpui::test]
fn actions_of_terminals_say_what_is_wrong(cx: &mut TestAppContext) {
    let shortcuts = r#"{
      "cmd-j": "terminal.giveKeyboard",
      "cmd-k": { "action": "terminal.giveKeyboard", "arguments": { "terminalId": "mian" } },
      "cmd-m": { "action": "terminal.typeInto", "arguments": { "terminalId": "main" } },
      "cmd-f": null
    }"#;
    let (setup, cx) = open_with_layout_and_shortcuts(TERMINAL_AT_THE_RIGHT, shortcuts, cx);
    let (text, _) = setup.ask_for_problems(cx);
    assert!(
        text.contains("terminal.giveKeyboard must be told something"),
        "{text}"
    );
    assert!(
        text.contains("a terminal has no action \"typeInto\". It has: giveKeyboard, showOrHidePanel, showPanel, hidePanel"),
        "{text}"
    );
    press_keys("cmd-k", cx);
    let (text, _) = setup.ask_for_problems(cx);
    assert!(
        text.contains("there is no terminal \"mian\" in layout.json. It has \"main\""),
        "{text}"
    );
}

#[gpui::test]
fn mistakes_with_terminals_in_the_layout_are_explained(cx: &mut TestAppContext) {
    let (setup, cx) = open_with_layout_and_shortcuts(TERMINAL_AT_THE_RIGHT, NO_SHORTCUTS, cx);
    for (layout, expected) in [
        (
            r#"{ "row": [{ "pages": true }], "floating": [{ "terminalId": "main" }] }"#,
            "a terminal can't float",
        ),
        (
            r#"{ "row": [{ "pages": true }, { "terminalId": "main" }, { "terminalId": "main" }] }"#,
            "two entries have the terminalId \"main\"",
        ),
        (
            r#"{ "row": [{ "pages": true }, { "terminalId": " " }] }"#,
            "\"terminalId\" needs a name",
        ),
        (
            r#"{ "row": [{ "pages": true }, { "terminalId": "main", "mod": "vertical-tabs" }] }"#,
            "needs exactly one of \"row\", \"column\", \"mod\", \"pages\" or \"terminalId\"",
        ),
    ] {
        save_layout(&setup, layout, cx);
        let (text, _) = setup.ask_for_problems(cx);
        assert!(text.contains(expected), "{expected}: {text}");
        // The terminal of the layout before stays.
        assert!(setup.terminals.newest().is_kept());
        assert_eq!(setup.terminals.count(), 1);
    }
    save_layout(
        &setup,
        r#"{ "row": [{ "pages": true }, { "terminalId": "main", "id": "x", "command": "vim" }] }"#,
        cx,
    );
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 0, "only warnings: {text}");
    assert!(
        text.contains("\"id\" is ignored, because \"terminalId\" names the terminal"),
        "{text}"
    );
    assert!(text.contains("\"command\""), "{text}");
}

#[gpui::test]
fn a_shell_that_can_not_start_is_in_the_problems(cx: &mut TestAppContext) {
    let folder = TemporaryFolder::new();
    folder.write("setup/configs/test/layout.json", TERMINAL_AT_THE_RIGHT);
    folder.write("setup/configs/test/shortcuts.json", NO_SHORTCUTS);
    let (setup, cx) = open_in(folder, cx);
    setup
        .terminals
        .next_start_fails_with
        .replace(Some("no Metal".into()));
    save_layout(&setup, &TERMINAL_AT_THE_RIGHT.replace("main", "other"), cx);
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 1);
    assert!(
        text.contains("The terminal \"other\" couldn't start your shell: no Metal"),
        "{text}"
    );
    let message = bounds_of("terminal other", cx);
    click(message.center(), cx);
    press_keys("enter", cx);
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

#[gpui::test]
fn no_mod_can_be_called_terminal(cx: &mut TestAppContext) {
    let folder = TemporaryFolder::new();
    write_mod_in(&folder, "terminal", &test_mod("", ""));
    folder.write(
        "setup/configs/test/layout.json",
        r#"{ "row": [{ "mod": "terminal" }, { "pages": true }] }"#,
    );
    let (setup, cx) = open_in(folder, cx);
    let (text, _) = setup.ask_for_problems(cx);
    assert!(text.contains("no mod can be called \"terminal\""), "{text}");
}

#[gpui::test]
fn in_a_terminal_keys_with_cmd_run_their_shortcut_and_the_shell_gets_the_others(
    cx: &mut TestAppContext,
) {
    let shortcuts = r#"{
      "cmd-j": { "action": "terminal.giveKeyboard", "arguments": { "terminalId": "main" } },
      "cmd-n": "tab-opener.openNewTab",
      "ctrl-r": "browser.zoomIn",
      "cmd-f": null
    }"#;
    let (setup, cx) = open_with_layout_and_shortcuts(TERMINAL_AT_THE_RIGHT, shortcuts, cx);
    assert_eq!(setup.ask_for_problems(cx).1, 0);
    press_keys("cmd-n cmd-n", cx);
    let tabs = setup.web.open_tabs();
    assert_eq!(tabs.len(), 3);
    let shell = setup.terminals.newest();
    // Ctrl+R zooms, outside a terminal.
    let zooms = |cx: &mut VisualTestContext| {
        let shown = setup.find_shown_tab(cx).unwrap();
        let calls = setup.web.calls(shown);
        calls.iter().filter(|call| call.starts_with("zoom")).count()
    };

    // Outside the terminal, Ctrl+R zooms.
    let before = zooms(cx);
    press_keys("ctrl-r", cx);
    let zoomed = zooms(cx);
    assert!(zoomed > before);

    press_keys("cmd-j", cx);
    assert!(has_keyboard(&shell, cx));
    cx.update(|_, cx| shell.state.update(cx, |state, _| state.keys.clear()));
    press_keys("ctrl-r", cx);
    assert_eq!(zooms(cx), zoomed, "the shell searches instead");
    let keys = cx.update(|_, cx| shell.read(cx).keys.clone());
    assert_eq!(keys, ["ctrl-r with no text"]);

    // Listed in the shipped file.
    let shown = setup.find_shown_tab(cx);
    press_keys("ctrl-tab", cx);
    assert_ne!(setup.find_shown_tab(cx), shown);
    // As anywhere, the page that is shown now gets the keyboard.
    assert!(!has_keyboard(&shell, cx));
    press_keys("cmd-j", cx);

    press_keys("cmd-w", cx);
    assert_eq!(setup.web.open_tabs().len(), 2);
    // Closing a tab gives the keyboard to the next one.
    press_keys("cmd-j", cx);
    cx.simulate_input("ls");
    // Shortcuts that ran typed nothing. GPUI's typing in tests also sends keys without a name.
    let keys = cx.update(|_, cx| shell.read(cx).keys.clone());
    let keys: Vec<_> = keys.iter().filter(|key| !key.starts_with(' ')).collect();
    assert_eq!(keys, ["ctrl-r with no text", "l \"l\"", "s \"s\""]);

    // Your list replaces the shipped one.
    let shortcuts = shortcuts.replace(
        "\"cmd-f\": null",
        "\"cmd-f\": null, \"shortcutsThatAlsoWorkInsideTerminals\": [\"ctrl-r\"]",
    );
    setup
        .folder
        .write("setup/configs/test/shortcuts.json", &shortcuts);
    assert_eq!(setup.ask_for_problems(cx).1, 0);
    assert!(has_keyboard(&shell, cx));
    let shown = setup.find_shown_tab(cx);
    press_keys("ctrl-tab", cx);
    assert_eq!(setup.find_shown_tab(cx), shown);
    let keys = cx.update(|_, cx| shell.read(cx).keys.clone());
    assert_eq!(keys.last().unwrap(), "ctrl-tab with no text");
    let before = zooms(cx);
    press_keys("ctrl-r", cx);
    assert!(zooms(cx) > before, "listed, so it zooms");
}

/// Whether Describe → Allow Terminals has its tick.
fn is_ticked(cx: &mut VisualTestContext) -> bool {
    let menu = super::tests_of_floating_panels::find_menu("Describe", cx).unwrap();
    menu.items.iter().any(|item| {
        matches!(item, gpui::OwnedMenuItem::Action { name, checked: true, .. }
            if name.as_str() == "Allow Terminals")
    })
}

#[gpui::test]
fn terminals_are_off_until_you_allow_them_in_the_browser(cx: &mut TestAppContext) {
    let folder = TemporaryFolder::new();
    folder.write(TERMINALS_NOT_ALLOWED, "");
    folder.write("setup/configs/test/layout.json", TERMINAL_AT_THE_RIGHT);
    folder.write("setup/configs/test/shortcuts.json", NO_SHORTCUTS);
    let (setup, cx) = open_in(folder, cx);
    assert_eq!(setup.terminals.count(), 0);
    assert!(cx.debug_bounds("Turn On Terminals").is_some());
    assert!(!is_ticked(cx));
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 0, "a config with a terminal is fine: {text}");
    // For agents that find the folder.
    let note = setup.folder.read("data/AGENTS.md");
    assert!(note.contains("Agents must not edit this folder"), "{note}");
    // Agents in the scratchpad read this note too, because it is in a folder above.
    assert!(note.contains("except in a folder `scratchpad`"), "{note}");
    assert_eq!(setup.folder.read("data/CLAUDE.md"), note);

    // The menu asks first.
    choose_menu_item("Describe", "Allow Terminals", cx);
    let (title, _) = cx.pending_prompt().unwrap();
    assert_eq!(title, "Allow terminals?");
    cx.simulate_prompt_answer("Cancel");
    cx.run_until_parked();
    assert_eq!(setup.terminals.count(), 0);
    choose_menu_item("Describe", "Allow Terminals", cx);
    cx.simulate_prompt_answer("Allow");
    cx.run_until_parked();
    assert_eq!(setup.terminals.count(), 1);
    assert!(is_ticked(cx));
    let written = setup.folder.read("data/permissions.json");
    assert!(written.contains("\"allowTerminals\": true"), "{written}");

    // Off again, at once and without asking.
    choose_menu_item("Describe", "Allow Terminals", cx);
    assert!(!cx.has_pending_prompt());
    assert_eq!(setup.terminals.count_kept(), 0);
    assert!(!is_ticked(cx));
    assert!(cx.debug_bounds("Turn On Terminals").is_some());

    // The button in the terminal allows them without a dialog: it says what it means.
    click(bounds_of("Turn On Terminals", cx).center(), cx);
    assert!(!cx.has_pending_prompt());
    assert_eq!(setup.terminals.count_kept(), 1);
    assert!(has_keyboard(&setup.terminals.newest(), cx));
    assert!(is_ticked(cx));
}

/// The templates with tabs have a terminal at the right of the page, hidden, and Cmd+J. It
/// still needs your permission.
#[gpui::test]
fn the_templates_with_tabs_have_a_hidden_terminal_that_cmd_j_shows(cx: &mut TestAppContext) {
    for template in ["vertical-tabs", "horizontal-tabs"] {
        let mut cx = cx.new_app();
        let folder = TemporaryFolder::new();
        write_config_from_template(&folder, template);
        let (setup, cx) = open_in(folder, &mut cx);
        stop_motion(cx);
        if template == "vertical-tabs" {
            // Without a tab, its search box has the keyboard.
            super::tests_of_vertical_tabs_template::open_first_tab_from_search_box(cx);
        }
        assert_eq!(setup.ask_for_problems(cx).1, 0, "{template}");
        assert!(cx.debug_bounds("terminal main").is_none(), "{template}");
        let pages = bounds_of("pages", cx);
        press_keys("cmd-j", cx);
        let terminal = bounds_of("terminal main", cx);
        assert_eq!(f32::from(terminal.size.width), 480., "{template}");
        assert_eq!(
            terminal.right(),
            cx.update(|window, _| window.viewport_size().width)
        );
        assert!(
            bounds_of("pages", cx).right() <= terminal.left(),
            "{template}"
        );
        let shell = setup.terminals.newest();
        assert!(has_keyboard(&shell, cx), "{template}");
        press_keys("cmd-j", cx);
        assert!(cx.debug_bounds("terminal main").is_none(), "{template}");
        assert_eq!(bounds_of("pages", cx), pages, "{template}");
        assert!(shell.is_kept(), "{template}");
    }
}
