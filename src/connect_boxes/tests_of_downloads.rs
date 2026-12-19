//! What mods can do wrong with downloads, and what happens when nobody helps. The usual way
//! is in the checklist, in tests_of_test_config.rs.

use super::{tests::*, tests_of_test_config::read_from};
use crate::temporary_folder::TemporaryFolder;
use gpui::{TestAppContext, VisualTestContext};
use std::path::Path;
use uuid::Uuid;

/// Opens a browser with data mods that say this about each file.
fn open_with_answers<'a>(
    answers: &[(&str, &str)],
    cx: &'a mut TestAppContext,
) -> (Setup, &'a mut VisualTestContext) {
    let folder = TemporaryFolder::new();
    for (name, answer) in answers {
        let code = format!(
            r#"export default {{
                decisions: {{ "download.onStartDecision": (file) => ({answer}) }},
                events: {{
                    "download.onFinish": (event) => console.log("finish", JSON.stringify(event)),
                    "download.onFail": (event) => console.log("fail", JSON.stringify(event)),
                }},
            }};"#
        );
        write_mod_of_kind(&folder, "data", name, &code);
    }
    open_in(folder, cx)
}

fn send(setup: &Setup, name: &str, cx: &mut VisualTestContext) -> Uuid {
    let tab = setup.web.open_tabs()[0];
    let files = setup.web.files.clone();
    files.send(tab, "https://example.com/a", name, None, cx)
}

fn heard(setup: &Setup) -> Vec<String> {
    let said = setup.take_problems().into_iter();
    said.filter(|said| said.contains(" info: ")).collect()
}

#[gpui::test]
fn a_folder_that_is_not_allowed_is_a_problem_and_you_are_asked(cx: &mut TestAppContext) {
    for folder in [
        "~/Library/LaunchAgents",
        "~/.ssh",
        "Documents",
        "SETUP/mods",
    ] {
        let mut cx = cx.new_app();
        let temporary = TemporaryFolder::new();
        let setup_folder = temporary.path().join("setup").display().to_string();
        let folder = folder.replace("SETUP", &setup_folder);
        let code = format!(
            r#"export default {{ decisions: {{
                "download.onStartDecision": () => ({{ where: "folder", folder: "{folder}" }}),
            }} }};"#
        );
        write_mod_of_kind(&temporary, "data", "wrong", &code);
        let (setup, cx) = open_in(temporary, &mut cx);
        send(&setup, "a.txt", cx);
        assert!(cx.did_prompt_for_new_path(), "{folder}");
        let (text, exit_code) = setup.ask_for_problems(cx);
        assert_eq!(exit_code, 1);
        let expected = "wrong: its answer to download.onStartDecision was ignored: ";
        assert!(text.contains(expected), "{text}");
    }
}

#[gpui::test]
fn you_are_asked_if_no_mod_answers(cx: &mut TestAppContext) {
    // It takes the place of the shipped one, and has no opinion.
    for silent in [
        "{}",
        "{ decisions: { \"download.onStartDecision\": () => {} } }",
    ] {
        let mut cx = cx.new_app();
        let folder = TemporaryFolder::new();
        let code = format!("export default {silent};");
        write_mod_of_kind(&folder, "data", "downloads", &code);
        let (setup, cx) = open_in(folder, &mut cx);
        send(&setup, "a.txt", cx);
        wait_until_saves_are_noticed(cx);
        assert!(cx.did_prompt_for_new_path(), "{silent}");
    }
}

#[gpui::test]
fn a_mod_can_refuse_a_file(cx: &mut TestAppContext) {
    let (setup, cx) = open_with_answers(&[("refuses", r#"{ where: "nowhere" }"#)], cx);
    let id = send(&setup, "a.txt", cx);
    let transfer = setup.web.files.look_at(id);
    assert!(transfer.is_stopped && transfer.saved_to.is_none());
    assert!(!cx.did_prompt_for_new_path());
    assert!(heard(&setup).is_empty());
}

#[gpui::test]
fn mods_hear_the_final_name_and_size(cx: &mut TestAppContext) {
    let answer = r#"{ where: "folder", folder: "~/New/Folder" }"#;
    let (setup, cx) = open_with_answers(&[("chooses", answer)], cx);
    let id = send(&setup, "../.a.txt", cx);
    // Something else takes the name meanwhile.
    setup.folder.write("home/New/Folder/-.a.txt", "other");
    setup.take_problems();
    setup.web.files.finish(id, "whole", cx);
    wait_until_saves_are_noticed(cx);
    let heard = heard(&setup);
    assert_eq!(heard.len(), 1, "{heard:?}");
    let event = heard[0].strip_prefix("chooses info: finish ").unwrap();
    let event: serde_json::Value = serde_json::from_str(event).unwrap();
    let download = &event["download"];
    let file = setup.folder.path().join("home/New/Folder/-.a 2.txt");
    assert_eq!(download["fileName"], "-.a 2.txt");
    assert_eq!(download["file"], file.display().to_string());
    assert_eq!(download["bytes"], 5);
    assert_eq!(std::fs::read_to_string(file).unwrap(), "whole");
    assert_eq!(setup.folder.read("home/New/Folder/-.a.txt"), "other");
}

#[gpui::test]
fn a_place_that_goes_away_is_a_failure(cx: &mut TestAppContext) {
    let answer = r#"{ where: "folder", folder: "~/New" }"#;
    let (setup, cx) = open_with_answers(&[("chooses", answer)], cx);
    let id = send(&setup, "a.txt", cx);
    std::fs::remove_dir_all(setup.folder.path().join("home/New")).unwrap();
    setup.take_problems();
    setup.web.files.finish(id, "whole", cx);
    wait_until_saves_are_noticed(cx);
    let heard = heard(&setup);
    assert_eq!(heard.len(), 1, "{heard:?}");
    assert!(heard[0].contains("info: fail "), "{heard:?}");
    let unfinished = setup.folder.path().join("data/unfinished-downloads");
    assert_eq!(std::fs::read_dir(unfinished).unwrap().count(), 0);
}

/// There are two downloads, and the questions come one at a time.
#[gpui::test]
fn dialogs_wait_in_line(cx: &mut TestAppContext) {
    let (setup, cx) = open(None, cx);
    let (first, second) = (send(&setup, "a", cx), send(&setup, "b", cx));
    cx.simulate_new_path_selection(|_| None);
    cx.run_until_parked();
    assert!(setup.web.files.look_at(first).is_stopped);
    assert!(!setup.web.files.look_at(second).is_stopped);
    cx.simulate_new_path_selection(|_| None);
    cx.run_until_parked();
    assert!(setup.web.files.look_at(second).is_stopped);
}

#[gpui::test]
fn quitting_leaves_no_half_files(cx: &mut TestAppContext) {
    let mut app = cx.new_app();
    let answer = r#"{ where: "folder", folder: "~/New" }"#;
    let (setup, window) = open_with_answers(&[("chooses", answer)], &mut app);
    let id = send(&setup, "a.txt", window);
    setup.web.files.receive(id, "half");
    let unfinished = setup.folder.path().join("home/New/a.txt.download");
    assert!(unfinished.exists());
    app.quit();
    assert!(setup.web.files.look_at(id).is_stopped && !unfinished.exists());
}

#[gpui::test]
fn a_view_is_told_what_it_did_wrong(cx: &mut TestAppContext) {
    for (code, expected) in [
        (
            "downloads.cancelDownload('first');",
            "cancelDownload() needs the `id` of a download, but got \"first\"",
        ),
        (
            "downloads.showFileInFinder('a.txt');",
            "showFileInFinder() needs the full path of a file",
        ),
        (
            "downloads.showFileInFinder('/nowhere/a.txt');",
            "/nowhere/a.txt isn't there any more",
        ),
    ] {
        let mut cx = cx.new_app();
        let code = format!(
            "import * as downloads from \"core/downloads\";\n{}",
            test_mod("", code)
        );
        let (setup, cx) = open(Some(&code), &mut cx);
        click_panel(100., cx);
        let (text, exit_code) = setup.ask_for_problems(cx);
        assert_eq!(exit_code, 1, "{text}");
        assert!(text.contains(expected), "{text}");
        assert!(setup.shown_files.borrow().is_empty());
    }
}

/// A view that says how often it was drawn, and what it saw of the first download.
#[gpui::test]
fn views_see_progress_twice_a_second_at_most(cx: &mut TestAppContext) {
    let answer = r#"{ where: "folder", folder: "~/New" }"#;
    let view = r#"import { View, div } from "gpui-kit";
import { getRunningDownloads } from "core/downloads";
export default class Watcher extends View {
  render() {
    console.log("drawn", JSON.stringify(getRunningDownloads().map((it) => it.receivedBytes)));
    return div();
  }
}"#;
    let (setup, cx) = open_with_answers(&[("chooses", answer)], cx);
    setup.write_mod("vertical-tabs", view);
    wait_until_saves_are_noticed(cx);
    let id = send(&setup, "a.txt", cx);
    setup.take_problems();
    let mut contents = String::new();
    for _ in 0..20 {
        contents.push('a');
        setup.web.files.receive(id, &contents);
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(100));
        cx.run_until_parked();
    }
    let drawn = setup.take_problems();
    assert!((3..=5).contains(&drawn.len()), "{drawn:?}");
    assert!(drawn.last().unwrap().ends_with("drawn [20]"), "{drawn:?}");
    // Nothing looks again once it has ended.
    setup.web.files.finish(id, "whole", cx);
    wait_until_saves_are_noticed(cx);
    setup.take_problems();
    wait_until_saves_are_noticed(cx);
    assert!(setup.take_problems().is_empty());
    assert!(Path::new(&setup.folder.path().join("home/New/a.txt")).exists());
}

#[gpui::test]
fn many_downloads_at_once_open_the_list_without_a_warning(cx: &mut TestAppContext) {
    let folder = TemporaryFolder::new();
    let code = r#"export default { decisions: {
        "download.onStartDecision": () => ({ where: "folder", folder: "~/New" }),
    } };"#;
    write_mod_of_kind(&folder, "data", "chooses", code);
    let (setup, cx) = open_in(folder, cx);
    for number in 0..10 {
        send(&setup, &format!("{number}.txt"), cx);
    }
    wait_until_saves_are_noticed(cx);
    assert!(
        cx.debug_bounds("panel floating downloads-list").is_some(),
        "the list is closed"
    );
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 0, "{text}");
}

/// Such as a website that hung up because you took long to choose.
#[gpui::test]
fn one_that_broke_before_you_chose_is_a_failure(cx: &mut TestAppContext) {
    let (setup, cx) = open(None, cx);
    let id = send(&setup, "a.txt", cx);
    setup.web.files.fail(id, "The connection was lost.", cx);
    let file = setup.folder.path().join("home/Downloads/a.txt");
    cx.simulate_new_path_selection(|_| Some(file.clone()));
    wait_until_saves_are_noticed(cx);
    assert!(setup.web.files.look_at(id).is_stopped && !file.exists());
    let ended = read_from("downloads", "endedDownloads", &setup, cx);
    assert_eq!(ended[0]["problem"], "The connection was lost.");
}

/// Two with one name, at the same time, and one that was there already.
#[gpui::test]
fn unfinished_files_never_replace_anything(cx: &mut TestAppContext) {
    let answer = r#"{ where: "folder", folder: "~/New" }"#;
    let (setup, cx) = open_with_answers(&[("chooses", answer)], cx);
    setup.folder.write("home/New/a.txt.download", "yours");
    let (first, second) = (send(&setup, "a.txt", cx), send(&setup, "a.txt", cx));
    setup.web.files.receive(first, "fir");
    setup.web.files.receive(second, "sec");
    assert_eq!(setup.folder.read("home/New/a.txt 2.download"), "fir");
    assert_eq!(setup.folder.read("home/New/a.txt 3.download"), "sec");
    setup.web.files.finish(second, "second", cx);
    // Two that end at the same moment get their names in any order.
    wait_until_saves_are_noticed(cx);
    setup.web.files.finish(first, "first", cx);
    wait_until_saves_are_noticed(cx);
    let files = std::fs::read_dir(setup.folder.path().join("home/New")).unwrap();
    assert_eq!(files.count(), 3);
    assert_eq!(setup.folder.read("home/New/a.txt.download"), "yours");
    assert_eq!(setup.folder.read("home/New/a.txt"), "second");
    assert_eq!(setup.folder.read("home/New/a 2.txt"), "first");
}

#[gpui::test]
fn a_file_can_be_complete_before_you_choose(cx: &mut TestAppContext) {
    let (setup, cx) = open(None, cx);
    let id = send(&setup, "a.txt", cx);
    setup.web.files.finish(id, "whole", cx);
    wait_until_saves_are_noticed(cx);
    let file = setup.folder.path().join("home/Downloads/a.txt");
    assert!(!file.exists());
    cx.simulate_new_path_selection(|_| Some(file.clone()));
    wait_until_saves_are_noticed(cx);
    assert_eq!(std::fs::read_to_string(file).unwrap(), "whole");
    let left = setup.folder.path().join("home/Downloads");
    assert_eq!(std::fs::read_dir(left).unwrap().count(), 1);
}
