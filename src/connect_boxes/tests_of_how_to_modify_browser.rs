//! The page that explains how to modify the browser, in every config that ships, and whether
//! what it copies works.

use super::{
    tests::*, tests_of_default_modern::open_default_modern,
    tests_of_default_traditional::open_default_traditional, tests_of_floating_panels::*,
};
use gpui::{ClipboardItem, Pixels, Point, TestAppContext, VisualTestContext, point, px, size};
use std::{collections::BTreeSet, fs, process::Command};

const WHAT_TO_COPY: &str = include_str!("../../mods/how-to-modify-browser/what-to-copy.js");
/// Where the buttons at the right are, from the middle of the page.
const RIGHT_BUTTONS: f32 = 322.;
/// What opens each agent, in the order of the page.
const AGENTS: [&str; 4] = ["claude", "codex", "grok", "opencode"];

pub(super) fn open_page_from_menu(cx: &mut VisualTestContext) {
    // So big that nothing has to scroll, also beside other panels. And only in a window that is
    // active does the address field hear that it lost the keyboard, and hide its suggestions.
    cx.update(|window, _| window.activate_window());
    cx.simulate_resize(size(px(1700.), px(2600.)));
    cx.run_until_parked();
    choose_menu_item("Mods", "How to Modify Your Browser…", cx);
    cx.run_until_parked();
}

/// What is copied by a click there, if anything.
fn click_and_read_copied(at: Point<Pixels>, cx: &mut VisualTestContext) -> Option<String> {
    cx.update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_string("nothing".into())));
    click(at, cx);
    let copied = cx.update(|_, cx| cx.read_from_clipboard()?.text());
    copied.filter(|copied| copied != "nothing")
}

/// Clicks everywhere in a column of the page, `from_middle` pixels from its middle, and says
/// what was copied and where.
fn click_down_the_page(
    from_middle: f32,
    cx: &mut VisualTestContext,
) -> Vec<(String, Point<Pixels>)> {
    let pages = bounds_of("pages", cx);
    let x = pages.center().x + px(from_middle);
    let heights = (0..).map(|row| pages.top() + px(row as f32 * 12. + 6.));
    let mut copied = Vec::new();
    for y in heights.take_while(|y| *y < pages.bottom()) {
        let at = point(x, y);
        if let Some(text) = click_and_read_copied(at, cx) {
            copied.push((text, at));
        }
    }
    copied
}

fn write_message_for_any_agent(setup: &Setup) -> String {
    let folder = setup.folder.path().join("setup");
    let folder = folder.display();
    format!("Read AGENTS.md in {folder}, then help me change my browser.")
}

/// Presses everything at the right of the page, and returns all that it copied.
pub(super) fn copy_what_is_at_the_right(cx: &mut VisualTestContext) -> BTreeSet<String> {
    let copied = click_down_the_page(RIGHT_BUTTONS, cx).into_iter();
    copied.map(|(text, _)| text).collect()
}

/// Presses everything on the page, and returns all that it copied.
fn copy_everything(setup: &Setup, cx: &mut VisualTestContext) -> BTreeSet<String> {
    const LEFT_BUTTONS: f32 = 140.;
    const LEFT_GROUPS: f32 = -280.;
    let folder = setup.folder.path().join("setup");
    let command = |agent: &str| format!("cd '{}' && {agent}", folder.display());
    let first = click_down_the_page(RIGHT_BUTTONS, cx);
    // The sweep may have chosen another agent on its way, so the command can be anyone's.
    let message = write_message_for_any_agent(setup);
    let commands = AGENTS.map(command);
    let is_for_agent = |text: &String| *text == message || commands.contains(text);
    let found = first.iter().find(|(text, _)| is_for_agent(text));
    let copies_command = found.expect("one of the agents is chosen").1;
    // It moves by a line or two, because the text above and in it isn't as long for everyone. Further up are the agents.
    let read_command = |cx: &mut VisualTestContext| {
        (-3..=3).find_map(|row| {
            let at = copies_command + point(px(0.), px(row as f32 * 12.));
            click_and_read_copied(at, cx).filter(is_for_agent)
        })
    };

    // The agents are somewhere above on the left, and the arrow keys choose the next one.
    let choose_agent = |at: Point<Pixels>, number: usize, cx: &mut VisualTestContext| {
        click(at, cx);
        for _ in 0..number {
            press_keys("right", cx);
        }
    };
    let pages = bounds_of("pages", cx);
    let first_agent = (1..)
        .map(|row| copies_command.y - px(row as f32 * 12.))
        .take_while(|y| *y > pages.top())
        .map(|y| point(pages.center().x + px(LEFT_GROUPS), y))
        .find(|at| {
            // Clicking something else leaves the one that the last try chose.
            [(0, "claude"), (1, "codex")]
                .into_iter()
                .all(|(number, agent)| {
                    choose_agent(*at, number, cx);
                    read_command(cx) == Some(command(agent))
                })
        })
        .expect("the agents are above the command");

    let mut everything: Vec<_> = first;
    for number in 0..=AGENTS.len() {
        choose_agent(first_agent, number, cx);
        // Only the commands differ. The last of them is less than 300 pixels further down.
        for row in -3..25 {
            let at = copies_command + point(px(0.), px(row as f32 * 12.));
            everything.extend(click_and_read_copied(at, cx).map(|text| (text, at)));
        }
    }
    choose_agent(first_agent, 0, cx);
    for column in [LEFT_BUTTONS, LEFT_GROUPS] {
        everything.extend(click_down_the_page(column, cx));
    }
    everything.into_iter().map(|(text, _)| text).collect()
}

/// All that should be copied, from the same file as the page.
pub(super) fn list_everything_to_copy(setup: &Setup) -> BTreeSet<String> {
    let folder = setup.folder.path().join("setup");
    let folder = folder.display();
    let in_quotes = |line: &str| -> Vec<String> {
        let parts = line.split('"').skip(1).step_by(2);
        parts.map(String::from).collect()
    };
    let lines = WHAT_TO_COPY.lines().map(str::trim);
    let installers = lines
        .clone()
        .filter(|line| line.starts_with("installCommand: "));
    let requests = lines.filter(|line| {
        line.starts_with("requests: ") || line.starts_with("export const REQUEST_TO_UNDO")
    });
    let mut all: BTreeSet<_> = installers.chain(requests).flat_map(in_quotes).collect();
    assert_eq!(all.len(), AGENTS.len() + 9);
    all.extend(AGENTS.map(|agent| format!("cd '{folder}' && {agent}")));
    all.insert(folder.to_string());
    all.insert(write_message_for_any_agent(setup));
    all
}

/// The menu item shows the tab that is there, with the agent that was chosen in it.
fn open_the_page_twice(setup: &Setup, cx: &mut VisualTestContext) {
    let pages = setup.web.open_tabs().len();
    open_page_from_menu(cx);
    let copied = copy_everything(setup, cx);
    assert_eq!(copied, list_everything_to_copy(setup));
    let folder = setup.folder.path().join("setup");
    assert!(setup.shown_files.borrow().iter().all(|it| *it == folder));
    assert!(!setup.shown_files.borrow().is_empty());
    choose_menu_item("Tabs", "New Tab", cx);
    cx.run_until_parked();
    assert!(click_down_the_page(RIGHT_BUTTONS, cx).is_empty());
    open_page_from_menu(cx);
    assert!(!click_down_the_page(RIGHT_BUTTONS, cx).is_empty());
    press_keys("cmd-w", cx);
    // If it had opened twice, the other one would still be there.
    assert!(click_down_the_page(RIGHT_BUTTONS, cx).is_empty());
    assert!(setup.web.open_tabs().len() <= pages + 1);
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 0, "{text}");
}

#[gpui::test]
fn the_page_works_in_default_modern(cx: &mut TestAppContext) {
    let (setup, cx) = open_default_modern(cx);
    open_the_page_twice(&setup, cx);
}

#[gpui::test]
fn the_page_works_in_default_traditional(cx: &mut TestAppContext) {
    let (setup, cx) = open_default_traditional(cx);
    open_the_page_twice(&setup, cx);
}

#[gpui::test]
fn what_is_copied_works_for_a_folder_with_any_name(cx: &mut TestAppContext) {
    let (setup, cx) = open(None, cx);
    let name = r#"it's "my" $HOME; `x` \ folder"#;
    let folder = setup.folder.path().join(name);
    fs::create_dir(&folder).unwrap();
    let code = format!(
        r#"import {{ View, div }} from "gpui-kit";
import {{ writeCommandToOpen }} from "./what-to-copy.js";
export default class Mine extends View {{
  render() {{
    return div().id("area").size_full().on_click((event, cx) =>
      cx.write_to_clipboard(writeCommandToOpen({{ startsWith: "pwd -P" }}, {})));
  }}
}}"#,
        serde_json::to_string(&folder).unwrap()
    );
    write_mod_in(&setup.folder, "vertical-tabs", &code);
    let beside = "setup/configs/test/mods/vertical-tabs/what-to-copy.js";
    setup.folder.write(beside, WHAT_TO_COPY);
    wait_until_saves_are_noticed(cx);
    let at = bounds_of("panel vertical-tabs", cx).center();
    let command = click_and_read_copied(at, cx).expect("it copies the command");
    for shell in ["/bin/zsh", "/bin/sh"] {
        let ran = Command::new(shell).args(["-c", &command]).output().unwrap();
        let reached = String::from_utf8(ran.stdout).unwrap();
        let expected = folder.canonicalize().unwrap();
        assert_eq!(reached.trim_end_matches('\n'), expected.to_str().unwrap());
    }
}
