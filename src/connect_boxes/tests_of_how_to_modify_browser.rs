//! The page that explains how to modify the browser, in every template, and whether
//! what it copies works.

use super::{
    tests::*, tests_of_floating_panels::*, tests_of_horizontal_tabs_template::open_horizontal_tabs,
    tests_of_test_config::newest_tab, tests_of_vertical_tabs_template::open_vertical_tabs,
};
use gpui::{ClipboardItem, Pixels, Point, TestAppContext, VisualTestContext, point, px, size};
use std::{collections::BTreeSet, fs, process::Command};

const WHAT_TO_COPY: &str = include_str!("../../mods/how-to-modify-browser/what-to-copy.js");
/// Where the buttons at the right are, from the middle of the page.
const RIGHT_BUTTONS: f32 = 322.;
/// Where the agents, "Show in Finder" and half of the requests are.
const LEFT_BUTTONS: f32 = -280.;
/// What opens each agent, in the order of the page.
const AGENTS: [&str; 4] = ["claude", "codex", "grok", "opencode"];

pub(super) fn open_page_from_menu(cx: &mut VisualTestContext) {
    // So big that nothing has to scroll, also beside other panels. And only in a window that is
    // active does the address field hear that it lost the keyboard, and hide its suggestions.
    cx.update(|window, _| window.activate_window());
    cx.simulate_resize(size(px(1700.), px(2600.)));
    cx.run_until_parked();
    choose_menu_item("Mods", "Modify Your Browser…", cx);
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

fn write_command_to_open(setup: &Setup, number: usize) -> String {
    let folder = setup.folder.path().join("setup");
    let note = ": 'Open my Describe config folder and start my AI agent, ready to build my ideal browser. Agents, see AGENTS.md in the config folder'";
    format!("{note}\ncd '{}' && {}", folder.display(), AGENTS[number])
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

/// Presses everything on the page except the links, and returns all that it copied.
fn copy_everything(setup: &Setup, cx: &mut VisualTestContext) -> BTreeSet<String> {
    let first = click_down_the_page(RIGHT_BUTTONS, cx);
    // The sweep may have chosen another agent on its way, so the command can be anyone's.
    let message = write_message_for_any_agent(setup);
    let commands = [0, 1, 2, 3].map(|number| write_command_to_open(setup, number));
    let is_for_agent = |text: &String| *text == message || commands.contains(text);
    let found = first.iter().find(|(text, _)| is_for_agent(text));
    let copies_command = found.expect("one of the agents is chosen").1;
    // It is above the text, so it stays there for every agent.
    let read_command =
        |cx: &mut VisualTestContext| click_and_read_copied(copies_command, cx).filter(is_for_agent);

    let pages = bounds_of("pages", cx);
    let first_agent = (1..)
        .map(|row| copies_command.y - px(row as f32 * 12.))
        .take_while(|y| *y > pages.top())
        .map(|y| point(pages.center().x + px(LEFT_BUTTONS), y))
        .find(|at| {
            // Clicking something else leaves the one that the last try chose.
            [0, 1].into_iter().all(|number| {
                choose_agent(*at, number, cx);
                read_command(cx) == Some(write_command_to_open(setup, number))
            })
        })
        .expect("the agents are above the command");

    let mut everything: Vec<_> = first;
    for number in 0..=AGENTS.len() {
        choose_agent(first_agent, number, cx);
        everything.extend(read_command(cx).map(|text| (text, copies_command)));
    }
    everything.extend(click_down_the_page(LEFT_BUTTONS, cx));
    open_each_documentation(setup, first_agent, cx);
    everything.into_iter().map(|(text, _)| text).collect()
}

/// Chooses the first agent, and then the one that is `number` further with the arrow keys.
fn choose_agent(first_agent: Point<Pixels>, number: usize, cx: &mut VisualTestContext) {
    click(first_agent, cx);
    for _ in 0..number {
        press_keys("right", cx);
    }
}

/// The link of each agent opens its documentation in a new tab, and the page stays open.
fn open_each_documentation(setup: &Setup, first_agent: Point<Pixels>, cx: &mut VisualTestContext) {
    // It is beside "Show in Finder".
    const FROM_SHOW_IN_FINDER: f32 = 170.;
    let links = list_values_of("documentation");
    assert_eq!(links.len(), AGENTS.len());
    for (number, link) in links.iter().enumerate() {
        choose_agent(first_agent, number, cx);
        let shown = setup.shown_files.borrow().len();
        let show_in_finder = (1..40)
            .map(|row| first_agent + point(px(0.), px(row as f32 * 12.)))
            .find(|at| {
                click(*at, cx);
                setup.shown_files.borrow().len() > shown
            })
            .expect("Show in Finder is below the agents");
        let tabs = setup.web.open_tabs().len();
        click(show_in_finder + point(px(FROM_SHOW_IN_FINDER), px(0.)), cx);
        cx.run_until_parked();
        assert_eq!(setup.web.open_tabs().len(), tabs + 1, "{link}");
        let calls = setup.web.calls(newest_tab(setup));
        assert!(calls.iter().any(|call| call.contains(link)), "{calls:?}");
        press_keys("cmd-w", cx);
        open_page_from_menu(cx);
    }
}

/// What `name` is everywhere in the file that the page reads.
fn list_values_of(name: &str) -> Vec<String> {
    let start = format!("{name}: \"");
    let values = WHAT_TO_COPY.split(&start).skip(1);
    let values = values.map(|rest| rest.split('"').next().unwrap().to_string());
    values.collect()
}

/// All that should be copied, from the same file as the page.
pub(super) fn list_everything_to_copy(setup: &Setup) -> BTreeSet<String> {
    let mut all: BTreeSet<_> = list_values_of("request").into_iter().collect();
    assert_eq!(all.len(), 8);
    all.extend((0..AGENTS.len()).map(|number| write_command_to_open(setup, number)));
    all.insert(write_message_for_any_agent(setup));
    all
}

/// The menu item shows the tab that is there, with the agent that was chosen in it. The menu item
/// “New Tab” opens a tab in one template, and asks what to open in the other.
fn open_the_page_twice(setup: &Setup, cx: &mut VisualTestContext, typed_in_new_tab: Option<&str>) {
    let pages = setup.web.open_tabs().len();
    open_page_from_menu(cx);
    let copied = copy_everything(setup, cx);
    assert_eq!(copied, list_everything_to_copy(setup));
    let folder = setup.folder.path().join("setup");
    assert!(setup.shown_files.borrow().iter().all(|it| *it == folder));
    assert!(!setup.shown_files.borrow().is_empty());
    choose_menu_item("Tabs", "New Tab", cx);
    if let Some(text) = typed_in_new_tab {
        cx.simulate_input(text);
        press_keys("enter", cx);
    }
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
fn the_page_works_in_vertical_tabs(cx: &mut TestAppContext) {
    let (setup, cx) = open_vertical_tabs(cx);
    open_the_page_twice(&setup, cx, Some("other.example"));
}

#[gpui::test]
fn the_page_works_in_horizontal_tabs(cx: &mut TestAppContext) {
    let (setup, cx) = open_horizontal_tabs(cx);
    open_the_page_twice(&setup, cx, None);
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
