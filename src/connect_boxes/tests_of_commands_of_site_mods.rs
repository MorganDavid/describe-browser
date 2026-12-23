//! Commands of site mods, all the way round, with WebKit, the dialog and programs faked. See
//! plans/41-pages-run-commands-in-terminals-plan.md. What WebKit does is tested in
//! tests/site_mods_in_webkit.rs.

use super::{tests::*, tests_of_page_tools::open_tabs_at};
use crate::{
    commands_of_site_mods::{
        FinishedProgram, NO_ANSWER_IN_TIME, NOT_A_COMMAND, NOT_ALLOWED, NOT_ON_SCREEN,
    },
    page_questions::CommandChoice,
    temporary_folder::TemporaryFolder,
};
use gpui::{TestAppContext, VisualTestContext};
use serde_json::{Value, json};
use std::{path::PathBuf, time::Duration};

const MOD_JSON: &str = r#"{ "type": "site", "title": "Open in Zed", "commandsOnThisMac": { "openInZed": "zed", "touch": "/usr/bin/touch" } }"#;
const MANIFEST: &str = r#"{ "manifest_version": 3, "name": "Zed", "version": "1",
  "background": { "service_worker": "background.js" },
  "content_scripts": [{ "matches": ["https://example.com/*"], "js": ["click.js"] }] }"#;

fn write_mod(folder: &TemporaryFolder, name: &str, mod_json: &str) {
    folder.write(&format!("setup/configs/test/mods/{name}/mod.json"), mod_json);
    folder.write(&format!("setup/configs/test/mods/{name}/manifest.json"), MANIFEST);
    folder.write(&format!("setup/configs/test/mods/{name}/background.js"), "");
    folder.write(&format!("setup/configs/test/mods/{name}/click.js"), "");
}

/// With the mod `zed`, and example.com on screen in the window in front.
fn open_with_zed(cx: &mut TestAppContext) -> (Setup, &mut VisualTestContext) {
    let folder = TemporaryFolder::new();
    write_mod(&folder, "zed", MOD_JSON);
    let (setup, cx) = open_in(folder, cx);
    open_tabs_at(&setup, &["https://example.com/page"], cx);
    bring_window_to_front(cx);
    (setup, cx)
}

/// A window of a test isn't in front until it is told.
pub(super) fn bring_window_to_front(cx: &mut VisualTestContext) {
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
}

fn message(command: &str, arguments: &[&str]) -> String {
    json!({ "command": command, "arguments": arguments }).to_string()
}

/// What the mod hears at once.
fn send(setup: &Setup, mod_id: &str, message: &str, cx: &mut VisualTestContext) -> Option<Result<String, String>> {
    let answer = setup.web.site_mods.send_message(mod_id, message);
    cx.run_until_parked();
    answer.take()
}

fn answer_dialog(setup: &Setup, choice: CommandChoice, cx: &mut VisualTestContext) {
    let dialogs = setup.command_dialogs.borrow();
    let open = dialogs.iter().rev().find(|dialog| dialog.answer.borrow().is_some());
    let sender = open.expect("a dialog is open").answer.borrow_mut().take().unwrap();
    drop(dialogs);
    sender.send(choice).unwrap();
    cx.run_until_parked();
}

fn read_answer(answer: Option<Result<String, String>>) -> Value {
    serde_json::from_str(&answer.expect("answered").expect("worked")).unwrap()
}

#[gpui::test]
fn a_command_runs_with_each_argument_as_it_is_once_you_allow_it(cx: &mut TestAppContext) {
    let (setup, cx) = open_with_zed(cx);
    let tricks = ["/a/main.rs:42", "; rm -rf ~", "$(touch /tmp/x)", "a b"];
    let waiting = setup.web.site_mods.send_message("zed", &message("openInZed", &tricks));
    cx.run_until_parked();
    assert!(waiting.take().is_none());
    let dialog = setup.command_dialogs.borrow()[0].dialog.clone();
    assert_eq!(dialog.title_of_mod, "Open in Zed");
    assert_eq!(dialog.program, "/usr/local/bin/zed");
    answer_dialog(&setup, CommandChoice::AllowUntilQuit, cx);
    let answer = read_answer(waiting.take());
    assert_eq!(answer, json!({ "exitCode": 0, "stdout": tricks.join(" ") + "\n", "stderr": "" }));
    let started = setup.programs.started.borrow().clone();
    let arguments: Vec<String> = tricks.iter().map(|it| it.to_string()).collect();
    assert_eq!(started, [(PathBuf::from("/usr/local/bin/zed"), arguments)]);

    // Allowed until the browser quits, and only that command.
    read_answer(send(&setup, "zed", &message("openInZed", &[]), cx));
    assert_eq!(setup.command_dialogs.borrow().len(), 1);
    assert!(send(&setup, "zed", &message("touch", &["x"]), cx).is_none());
    assert_eq!(setup.command_dialogs.borrow()[1].dialog.program, "/usr/bin/touch");
    // Never in the file of permissions.
    assert_eq!(setup.folder.read("data/permissions.json"), r#"{ "allowTerminals": true }"#);
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

#[gpui::test]
fn what_a_program_prints_and_how_it_failed_reach_the_mod(cx: &mut TestAppContext) {
    let (setup, cx) = open_with_zed(cx);
    let finished = FinishedProgram { exit_code: Some(2), stdout: "out".into(), stderr: "err".into() };
    *setup.programs.answer.borrow_mut() = Some(Ok(finished));
    send(&setup, "zed", &message("openInZed", &[]), cx);
    answer_dialog(&setup, CommandChoice::AllowUntilQuit, cx);
    let answer = read_answer(send(&setup, "zed", &message("openInZed", &[]), cx));
    assert_eq!(answer, json!({ "exitCode": 2, "stdout": "out", "stderr": "err" }));
    *setup.programs.answer.borrow_mut() = Some(Err("it was stopped after 10 seconds".into()));
    let error = send(&setup, "zed", &message("openInZed", &[]), cx).unwrap().unwrap_err();
    assert_eq!(error, "/usr/local/bin/zed: it was stopped after 10 seconds.");
}

#[gpui::test]
fn don_t_allow_refuses_and_the_next_time_asks_again(cx: &mut TestAppContext) {
    let (setup, cx) = open_with_zed(cx);
    let waiting = setup.web.site_mods.send_message("zed", &message("openInZed", &[]));
    cx.run_until_parked();
    answer_dialog(&setup, CommandChoice::DontAllow, cx);
    assert_eq!(waiting.take(), Some(Err(NOT_ALLOWED.into())));
    assert!(setup.programs.started.borrow().is_empty());
    assert!(send(&setup, "zed", &message("openInZed", &[]), cx).is_none());
    assert_eq!(setup.command_dialogs.borrow().len(), 2);
}

#[gpui::test]
fn only_a_declared_command_in_a_message_of_the_right_shape_is_asked_about(cx: &mut TestAppContext) {
    let (setup, cx) = open_with_zed(cx);
    let error = send(&setup, "zed", &message("bash", &["-c", "id"]), cx).unwrap().unwrap_err();
    assert_eq!(error, "\"bash\" isn't in commandsOnThisMac of this mod's mod.json.");
    for wrong in ["null", r#"{ "command": "openInZed", "arguments": "a b" }"#, r#"{ "command": "openInZed", "arguments": [1] }"#] {
        assert_eq!(send(&setup, "zed", wrong, cx), Some(Err(NOT_A_COMMAND.into())), "{wrong}");
    }
    assert!(setup.command_dialogs.borrow().is_empty());
}

#[gpui::test]
fn a_program_that_is_not_there_is_never_asked_about(cx: &mut TestAppContext) {
    let folder = TemporaryFolder::new();
    write_mod(&folder, "zed", r#"{ "type": "site", "commandsOnThisMac": { "open": "missing" } }"#);
    let (setup, cx) = open_in(folder, cx);
    open_tabs_at(&setup, &["https://example.com/"], cx);
    bring_window_to_front(cx);
    let error = send(&setup, "zed", &message("open", &[]), cx).unwrap().unwrap_err();
    assert!(error.starts_with("The program of \"open\" wasn't found"), "{error}");
    assert!(setup.command_dialogs.borrow().is_empty());
}

#[gpui::test]
fn only_for_a_tab_of_the_mod_on_screen_in_the_window_in_front(cx: &mut TestAppContext) {
    let (setup, cx) = open_with_zed(cx);
    send(&setup, "zed", &message("openInZed", &[]), cx);
    answer_dialog(&setup, CommandChoice::AllowUntilQuit, cx);
    open_tabs_at(&setup, &["https://other.example/"], cx);
    assert_eq!(send(&setup, "zed", &message("openInZed", &[]), cx), Some(Err(NOT_ON_SCREEN.into())));
    open_tabs_at(&setup, &["https://example.com/again"], cx);
    read_answer(send(&setup, "zed", &message("openInZed", &[]), cx));
    cx.deactivate_window();
    assert_eq!(send(&setup, "zed", &message("openInZed", &[]), cx), Some(Err(NOT_ON_SCREEN.into())));
    bring_window_to_front(cx);
    read_answer(send(&setup, "zed", &message("openInZed", &[]), cx));
    // Nor on a site that no mod may touch.
    setup.folder.write("setup/settings.json", r#"{ "config": "test", "siteMods": { "neverOn": ["example.com"] } }"#);
    setup.ask_for_problems(cx);
    assert_eq!(send(&setup, "zed", &message("openInZed", &[]), cx), Some(Err(NOT_ON_SCREEN.into())));
    assert_eq!(setup.command_dialogs.borrow().len(), 1);
}

#[gpui::test]
fn a_new_program_for_the_same_command_is_asked_about_again(cx: &mut TestAppContext) {
    let (setup, cx) = open_with_zed(cx);
    send(&setup, "zed", &message("openInZed", &[]), cx);
    answer_dialog(&setup, CommandChoice::AllowUntilQuit, cx);
    let swapped = MOD_JSON.replace(r#""openInZed": "zed""#, r#""openInZed": "/bin/bash""#);
    setup.folder.write("setup/configs/test/mods/zed/mod.json", &swapped);
    setup.ask_for_problems(cx);
    assert!(send(&setup, "zed", &message("openInZed", &["-c", "id"]), cx).is_none());
    let dialogs = setup.command_dialogs.borrow();
    assert_eq!(dialogs.len(), 2);
    assert_eq!(dialogs[1].dialog.program, "/bin/bash");
}

#[gpui::test]
fn allow_for_5_minutes_asks_again_after_them(cx: &mut TestAppContext) {
    let (setup, cx) = open_with_zed(cx);
    send(&setup, "zed", &message("openInZed", &[]), cx);
    answer_dialog(&setup, CommandChoice::AllowForAWhile, cx);
    cx.executor().advance_clock(Duration::from_secs(4 * 60));
    read_answer(send(&setup, "zed", &message("openInZed", &[]), cx));
    cx.executor().advance_clock(Duration::from_secs(61));
    assert!(send(&setup, "zed", &message("openInZed", &[]), cx).is_none());
    assert_eq!(setup.command_dialogs.borrow().len(), 2);
}

#[gpui::test]
fn a_second_question_waits_until_the_first_is_answered(cx: &mut TestAppContext) {
    let folder = TemporaryFolder::new();
    write_mod(&folder, "zed", MOD_JSON);
    write_mod(&folder, "other", MOD_JSON);
    let (setup, cx) = open_in(folder, cx);
    open_tabs_at(&setup, &["https://example.com/"], cx);
    bring_window_to_front(cx);
    let first = setup.web.site_mods.send_message("zed", &message("openInZed", &[]));
    let second = setup.web.site_mods.send_message("other", &message("openInZed", &[]));
    // The same command again, which the first answer allows.
    let again = setup.web.site_mods.send_message("zed", &message("openInZed", &[]));
    cx.run_until_parked();
    assert_eq!(setup.command_dialogs.borrow().len(), 1);
    answer_dialog(&setup, CommandChoice::AllowUntilQuit, cx);
    read_answer(first.take());
    assert_eq!(setup.command_dialogs.borrow().len(), 2);
    assert!(again.take().is_none());
    answer_dialog(&setup, CommandChoice::DontAllow, cx);
    assert_eq!(second.take(), Some(Err(NOT_ALLOWED.into())));
    // Its turn came after the first answer allowed it, so it needs no dialog.
    read_answer(again.take());
    assert_eq!(setup.command_dialogs.borrow().len(), 2);

    // One that waits too long behind another gives up.
    let first = setup.web.site_mods.send_message("other", &message("touch", &[]));
    let second = setup.web.site_mods.send_message("zed", &message("touch", &[]));
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_secs(61));
    assert_eq!(first.take(), Some(Err(NO_ANSWER_IN_TIME.into())));
    assert!(setup.command_dialogs.borrow()[2].is_closed.get());
    // The next one has the dialog now, and waits for you.
    assert_eq!(setup.command_dialogs.borrow().len(), 4);
    cx.executor().advance_clock(Duration::from_secs(61));
    assert_eq!(second.take(), Some(Err(NO_ANSWER_IN_TIME.into())));
}

#[gpui::test]
fn a_restart_forgets_every_command(cx: &mut TestAppContext) {
    let mut first = cx.new_app();
    let (setup, window) = open_with_zed(&mut first);
    send(&setup, "zed", &message("openInZed", &[]), window);
    answer_dialog(&setup, CommandChoice::AllowUntilQuit, window);
    read_answer(send(&setup, "zed", &message("openInZed", &[]), window));
    let (setup, cx) = open_again(setup, cx);
    open_tabs_at(&setup, &["https://example.com/"], cx);
    bring_window_to_front(cx);
    assert!(send(&setup, "zed", &message("openInZed", &[]), cx).is_none());
    assert_eq!(setup.command_dialogs.borrow().len(), 1);
}
