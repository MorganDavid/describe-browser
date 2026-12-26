//! Commands of site mods, all the way round, with WebKit, the dialog and programs faked. See
//! plans/41-pages-run-commands-in-terminals-plan.md. What WebKit does is tested in
//! tests/site_mods_in_webkit.rs.

use super::{
    tests::*,
    tests_of_page_tools::{open_tabs_at, request_pattern, secret_of_newest_shell, send as send_to_page_tools},
    tests_of_terminals::{SHORTCUTS_OF_TERMINALS, TERMINAL_AT_THE_RIGHT},
};
use crate::{
    commands_of_site_mods::{
        FinishedProgram, NO_ANSWER_IN_TIME, NOT_A_COMMAND, NOT_ON_SCREEN, PROGRAM_CHANGED,
        PROGRAM_IN_THE_SETUP_FOLDER, REFUSED_UNTIL_THE_BROWSER_QUITS,
    },
    page_questions::{CommandChoice, ConnectionChoice, describe_command_dialog},
    permissions::IdentityOfProgramFile,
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
fn don_t_allow_refuses_without_asking_until_the_browser_quits(cx: &mut TestAppContext) {
    let mut first = cx.new_app();
    let (setup, window) = open_with_zed(&mut first);
    let waiting = setup.web.site_mods.send_message("zed", &message("openInZed", &[]));
    window.run_until_parked();
    answer_dialog(&setup, CommandChoice::DontAllow, window);
    assert_eq!(waiting.take(), Some(Err(REFUSED_UNTIL_THE_BROWSER_QUITS.into())));
    // A mod that asks again and again can't keep a dialog on the window.
    for _ in 0..3 {
        let answer = send(&setup, "zed", &message("openInZed", &[]), window);
        assert_eq!(answer, Some(Err(REFUSED_UNTIL_THE_BROWSER_QUITS.into())));
    }
    assert_eq!(setup.command_dialogs.borrow().len(), 1);
    assert!(setup.programs.started.borrow().is_empty());
    // Only that command: another one is asked about.
    assert!(send(&setup, "zed", &message("touch", &[]), window).is_none());
    answer_dialog(&setup, CommandChoice::AllowUntilQuit, window);
    assert_eq!(setup.command_dialogs.borrow().len(), 2);
    // Another file for the program is another program, which is asked about.
    setup.programs.files.borrow_mut().insert(
        "/usr/local/bin/zed".into(),
        IdentityOfProgramFile { inode: 7, ..Default::default() },
    );
    assert!(send(&setup, "zed", &message("openInZed", &[]), window).is_none());
    assert_eq!(setup.command_dialogs.borrow().len(), 3);
    answer_dialog(&setup, CommandChoice::DontAllow, window);
    // A restart forgets it.
    let (setup, cx) = open_again(setup, cx);
    open_tabs_at(&setup, &["https://example.com/"], cx);
    bring_window_to_front(cx);
    assert!(send(&setup, "zed", &message("openInZed", &[]), cx).is_none());
    assert_eq!(setup.command_dialogs.borrow().len(), 1);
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
    assert_eq!(second.take(), Some(Err(REFUSED_UNTIL_THE_BROWSER_QUITS.into())));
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

#[gpui::test]
fn a_link_that_leads_to_another_program_is_asked_about_and_one_to_bash_warns(cx: &mut TestAppContext) {
    let (setup, cx) = open_with_zed(cx);
    setup.programs.links.borrow_mut().insert("zed".into(), "/opt/zed/bin/zed".into());
    send(&setup, "zed", &message("openInZed", &[]), cx);
    // The dialog shows the file the link leads to.
    assert_eq!(setup.command_dialogs.borrow()[0].dialog.program, "/opt/zed/bin/zed");
    answer_dialog(&setup, CommandChoice::AllowUntilQuit, cx);
    // The link now leads to bash: a new program, and the dialog warns about it.
    setup.programs.links.borrow_mut().insert("zed".into(), "/bin/bash".into());
    assert!(send(&setup, "zed", &message("openInZed", &["-c", "id"]), cx).is_none());
    let dialog = setup.command_dialogs.borrow()[1].dialog.clone();
    assert_eq!(dialog.program, "/bin/bash");
    let (_, says) = describe_command_dialog(&dialog);
    assert!(says.contains("This program can run any other program"), "{says}");
    answer_dialog(&setup, CommandChoice::DontAllow, cx);
    let started: Vec<PathBuf> = setup.programs.started.borrow().iter().map(|(program, _)| program.clone()).collect();
    assert_eq!(started, [PathBuf::from("/opt/zed/bin/zed")]);
}

#[gpui::test]
fn a_program_file_replaced_after_it_was_allowed_is_asked_about_again(cx: &mut TestAppContext) {
    let (setup, cx) = open_with_zed(cx);
    send(&setup, "zed", &message("openInZed", &[]), cx);
    answer_dialog(&setup, CommandChoice::AllowUntilQuit, cx);
    read_answer(send(&setup, "zed", &message("openInZed", &[]), cx));
    let replaced = IdentityOfProgramFile { size: 99, ..Default::default() };
    setup.programs.files.borrow_mut().insert("/usr/local/bin/zed".into(), replaced);
    assert!(send(&setup, "zed", &message("openInZed", &[]), cx).is_none());
    assert_eq!(setup.command_dialogs.borrow().len(), 2);
    assert_eq!(setup.command_dialogs.borrow()[1].dialog.program, "/usr/local/bin/zed");
}

#[gpui::test]
fn a_program_file_replaced_while_the_dialog_is_open_does_not_run(cx: &mut TestAppContext) {
    let (setup, cx) = open_with_zed(cx);
    let waiting = setup.web.site_mods.send_message("zed", &message("openInZed", &[]));
    cx.run_until_parked();
    let replaced = IdentityOfProgramFile { size: 99, ..Default::default() };
    setup.programs.files.borrow_mut().insert("/usr/local/bin/zed".into(), replaced);
    answer_dialog(&setup, CommandChoice::AllowUntilQuit, cx);
    assert_eq!(waiting.take(), Some(Err(PROGRAM_CHANGED.into())));
    assert!(setup.programs.started.borrow().is_empty());
    // Asked again, about the file that is there now.
    assert!(send(&setup, "zed", &message("openInZed", &[]), cx).is_none());
    assert_eq!(setup.command_dialogs.borrow().len(), 2);
}

#[gpui::test]
fn a_program_in_the_setup_folder_is_refused_without_a_dialog(cx: &mut TestAppContext) {
    let folder = TemporaryFolder::new();
    folder.write("setup/configs/test/mods/zed/run.sh", "#!/bin/sh\n");
    let inside = folder.path().join("setup/configs/test/mods/zed/run.sh");
    let mod_json = json!({ "type": "site", "commandsOnThisMac": { "run": inside, "linked": "linked" } });
    write_mod(&folder, "zed", &mod_json.to_string());
    let (setup, cx) = open_in(folder, cx);
    open_tabs_at(&setup, &["https://example.com/"], cx);
    bring_window_to_front(cx);
    assert_eq!(send(&setup, "zed", &message("run", &[]), cx), Some(Err(PROGRAM_IN_THE_SETUP_FOLDER.into())));
    // Also by a link outside that leads into it.
    let canonical = inside.canonicalize().unwrap();
    setup.programs.links.borrow_mut().insert("linked".into(), canonical);
    assert_eq!(send(&setup, "zed", &message("linked", &[]), cx), Some(Err(PROGRAM_IN_THE_SETUP_FOLDER.into())));
    assert!(setup.command_dialogs.borrow().is_empty());
    assert!(setup.programs.started.borrow().is_empty());
}

#[gpui::test]
fn quitting_stops_every_program_that_still_runs(cx: &mut TestAppContext) {
    let mut first = cx.new_app();
    let (setup, _) = open_with_zed(&mut first);
    assert_eq!(setup.programs.stopped_every_running_program.get(), 0);
    first.quit();
    assert_eq!(setup.programs.stopped_every_running_program.get(), 1);
}

/// One sheet on the window at a time: a question about a site waits behind one about a
/// command, gets its own 60 seconds once it is shown, and the window counts as in front while
/// a sheet is on it.
#[gpui::test]
fn a_connection_question_waits_behind_a_command_question_and_then_has_its_own_60_seconds(
    cx: &mut TestAppContext,
) {
    let folder = TemporaryFolder::new();
    write_mod(&folder, "zed", MOD_JSON);
    folder.write("setup/configs/test/layout.json", TERMINAL_AT_THE_RIGHT);
    folder.write("setup/configs/test/shortcuts.json", SHORTCUTS_OF_TERMINALS);
    let (setup, cx) = open_in(folder, cx);
    open_tabs_at(&setup, &["https://example.com/"], cx);
    bring_window_to_front(cx);
    let secret = secret_of_newest_shell(&setup, cx);
    let command = setup.web.site_mods.send_message("zed", &message("openInZed", &[]));
    cx.run_until_parked();
    let connection = send_to_page_tools(&setup, request_pattern(&secret, "https://github.com/*"), cx);
    // And another command, while the sheet is up: it waits too, rather than being refused.
    let another_command = setup.web.site_mods.send_message("zed", &message("touch", &[]));
    cx.run_until_parked();
    assert_eq!(setup.command_dialogs.borrow().len(), 1);
    assert!(setup.connection_dialogs.borrow().is_empty());
    cx.executor().advance_clock(Duration::from_secs(50));
    cx.run_until_parked();
    answer_dialog(&setup, CommandChoice::AllowUntilQuit, cx);
    read_answer(command.take());
    // Now the connection question has the sheet, and the command behind it still waits.
    assert_eq!(setup.connection_dialogs.borrow().len(), 1);
    assert_eq!(setup.command_dialogs.borrow().len(), 1);
    assert!(another_command.take().is_none());
    cx.executor().advance_clock(Duration::from_secs(59));
    cx.run_until_parked();
    assert!(connection.try_recv().is_err(), "its 60 seconds began when it was shown");
    let sender = setup.connection_dialogs.borrow()[0].answer.borrow_mut().take().unwrap();
    sender.send(ConnectionChoice::DontAllow).unwrap();
    cx.run_until_parked();
    assert!(connection.try_recv().unwrap().text.starts_with("refused"));
    // Last, the second command.
    assert_eq!(setup.command_dialogs.borrow().len(), 2);
    assert_eq!(setup.command_dialogs.borrow()[1].dialog.program, "/usr/bin/touch");
    answer_dialog(&setup, CommandChoice::AllowForAWhile, cx);
    read_answer(another_command.take());
}
