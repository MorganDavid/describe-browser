//! Page tools for agents in terminals, all the way round, with WebKit, shells and the dialog
//! faked. See plans/40-page-tools-over-mcp-plan.md.

use super::{
    tests::*,
    tests_of_terminals::{SHORTCUTS_OF_TERMINALS, TERMINAL_AT_THE_RIGHT, open_with_layout_and_shortcuts},
};
use std::path::Path;
use crate::{
    commands_for_agents::{Answer, Question, Request},
    page_questions::ConnectionChoice,
    page_tools_for_terminals::{
        A_TAB_WITH_A_SKILL, NO_SUCH_SKILL, MAY_NOT_USE_THE_TAB, NO_ANSWER_IN_TIME, NO_SUCH_TAB, NOT_IN_A_TERMINAL, WAITED_TOO_LONG_FOR_THE_USER,
        RESTART_TO_ASK_AGAIN, SHELL_HAS_ENDED, TERMINALS_ARE_OFF, TIME_RAN_OUT,
    },
    tabs::TabId,
    temporary_folder::TemporaryFolder,
};
use gpui::{TestAppContext, VisualTestContext};
use serde_json::Value;
use std::{sync::mpsc, time::Duration};

/// Two terminals, so that one can ask while the other's question is open.
const TWO_TERMINALS: &str = r#"{ "row": [
  { "mod": "vertical-tabs", "size": 240 },
  { "column": [{ "mod": "address-bar", "size": 44, "resizable": false }, { "pages": true }] },
  { "column": [{ "terminalId": "main" }, { "terminalId": "other" }], "size": 300 }
] }"#;

pub(super) fn open_with_a_terminal(cx: &mut TestAppContext) -> (Setup, &mut VisualTestContext) {
    open_with_layout_and_shortcuts(TERMINAL_AT_THE_RIGHT, SHORTCUTS_OF_TERMINALS, cx)
}

/// What `describe-browser mcp` would send. The answer may come later.
pub(super) fn send(setup: &Setup, request: Request, cx: &mut VisualTestContext) -> mpsc::Receiver<Answer> {
    let (question, answer) = Question::new(request);
    setup.questions_about_pages.unbounded_send(question).unwrap();
    cx.run_until_parked();
    answer
}

pub(super) fn ask(setup: &Setup, request: Request, cx: &mut VisualTestContext) -> Answer {
    send(setup, request, cx)
        .try_recv()
        .expect("answered at once")
}

/// Of the terminal that started last.
pub(super) fn secret_of_newest_shell(setup: &Setup, cx: &mut VisualTestContext) -> String {
    let shell = setup.terminals.newest();
    cx.update(|_, cx| shell.read(cx).secret.clone())
}

pub(super) fn list_tabs(setup: &Setup, secret: &str, cx: &mut VisualTestContext) -> Vec<Value> {
    let answer = ask(setup, Request::ListTabs { secret: secret.into() }, cx);
    assert_eq!(answer.exit_code, 0, "{}", answer.text);
    let listed: Value = serde_json::from_str(&answer.text).unwrap();
    listed["tabs"].as_array().unwrap().clone()
}

pub(super) fn request_pattern(secret: &str, pattern: &str) -> Request {
    Request::RequestConnection {
        secret: secret.into(),
        tab: None,
        pattern: Some(pattern.into()),
    }
}

pub(super) fn call(secret: &str, tab: TabId, tool: &str, arguments: &str) -> Request {
    Request::CallPageTool {
        secret: secret.into(),
        tab: tab.uuid().to_string(),
        tool: tool.into(),
        arguments: arguments.into(),
    }
}

/// Presses a button of the dialog that is open.
pub(super) fn answer_dialog(setup: &Setup, choice: ConnectionChoice, cx: &mut VisualTestContext) {
    let dialogs = setup.connection_dialogs.borrow();
    let open = dialogs.iter().rev().find(|dialog| dialog.answer.borrow().is_some());
    let sender = open.expect("a dialog is open").answer.borrow_mut().take().unwrap();
    drop(dialogs);
    sender.send(choice).unwrap();
    cx.run_until_parked();
}

/// Opens tabs at these addresses, the last one on screen. Returns them in that order.
pub(super) fn open_tabs_at(setup: &Setup, addresses: &[&str], cx: &mut VisualTestContext) -> Vec<TabId> {
    let mut tabs = Vec::new();
    for address in addresses {
        press_keys("cmd-n", cx);
        let tab = *setup.web.open_tabs().last().unwrap();
        setup.web.set_url(tab, address, cx);
        tabs.push(tab);
    }
    tabs
}

fn ids(listed: &[Value]) -> Vec<String> {
    listed.iter().map(|tab| tab["id"].as_str().unwrap().to_string()).collect()
}

fn id(tab: TabId) -> String {
    tab.uuid().to_string()
}

#[gpui::test]
fn only_a_running_shell_of_a_terminal_can_ask(cx: &mut TestAppContext) {
    let (setup, cx) = open_with_a_terminal(cx);
    let secret = secret_of_newest_shell(&setup, cx);
    for (secret, expected) in [("", NOT_IN_A_TERMINAL), ("not the secret", SHELL_HAS_ENDED)] {
        let answer = ask(&setup, Request::ListTabs { secret: secret.into() }, cx);
        assert_eq!((answer.text.as_str(), answer.exit_code), (expected, 1));
    }
    assert!(!list_tabs(&setup, &secret, cx).is_empty());
    // A shell that ended takes its secret with it.
    cx.update(|_, cx| setup.terminals.newest().end(cx));
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    let answer = ask(&setup, Request::ListTabs { secret }, cx);
    assert_eq!(answer.text, SHELL_HAS_ENDED);
}

#[gpui::test]
fn nothing_answers_while_terminals_are_off(cx: &mut TestAppContext) {
    let folder = TemporaryFolder::new();
    folder.write("setup/configs/test/layout.json", TERMINAL_AT_THE_RIGHT);
    folder.write("data/permissions.json", r#"{ "allowTerminals": false }"#);
    let (setup, cx) = open_in(folder, cx);
    let answer = ask(&setup, Request::ListTabs { secret: "a secret".into() }, cx);
    assert_eq!(answer.text, TERMINALS_ARE_OFF);
}

#[gpui::test]
fn the_agent_sees_the_5_tabs_shown_last_and_every_tab_it_may_use(cx: &mut TestAppContext) {
    let (setup, cx) = open_with_a_terminal(cx);
    let secret = secret_of_newest_shell(&setup, cx);
    let allowed = open_tabs_at(&setup, &["https://allowed.example/page?code=1#x"], cx)[0];
    let others = open_tabs_at(
        &setup,
        &[
            "https://a.example/?token=secret",
            "https://b.example/#reset",
            "https://c.example/",
            "https://d.example/",
            "https://e.example/",
            "https://f.example/",
        ],
        cx,
    );
    setup.web.give_tools(allowed, &["draft_comment"]);
    setup.web.give_tools(others[5], &["never_listed"]);
    let waiting = send(&setup, request_pattern(&secret, "https://allowed.example/*"), cx);
    answer_dialog(&setup, ConnectionChoice::AlwaysAllow, cx);
    assert!(waiting.try_recv().unwrap().text.starts_with("always allowed"));

    let listed = list_tabs(&setup, &secret, cx);
    // The one on screen first, then newest first, and the allowed one that isn't recent.
    let expected: Vec<_> = [others[5], others[4], others[3], others[2], others[1], allowed]
        .into_iter()
        .map(id)
        .collect();
    assert_eq!(ids(&listed), expected);
    assert_eq!(listed[0]["isOnScreen"], true);
    assert!(listed[1..].iter().all(|tab| tab["isOnScreen"] == false));
    // Not allowed: no tools, and the address without what can hold secrets.
    assert_eq!(listed[0]["mayUse"], false);
    assert!(listed[0].get("tools").is_none());
    assert_eq!(listed[4]["url"], "https://b.example/");
    let allowed_tab = &listed[5];
    assert_eq!(allowed_tab["mayUse"], true);
    assert_eq!(allowed_tab["url"], "https://allowed.example/page?code=1#x");
    assert_eq!(allowed_tab["tools"][0]["name"], "draft_comment");
    assert_eq!(allowed_tab["tools"][0]["description"], "Does draft_comment.");

    // Showing an older tab brings it to the front, and pushes the fifth out.
    click_panel(middle_of_row(2), cx);
    let listed = list_tabs(&setup, &secret, cx);
    assert_eq!(listed[0]["id"], id(others[0]), "{listed:?}");
    assert_eq!(listed[0]["url"], "https://a.example/");
    assert_eq!(listed[0]["isOnScreen"], true);
    assert!(!ids(&listed).contains(&id(others[1])));
    assert_eq!(listed.len(), 6);
}

#[gpui::test]
fn tools_are_called_only_on_tabs_the_terminal_may_use(cx: &mut TestAppContext) {
    let (setup, cx) = open_with_a_terminal(cx);
    let secret = secret_of_newest_shell(&setup, cx);
    let tabs = open_tabs_at(&setup, &["https://allowed.example/a", "https://other.example/"], cx);
    for tab in &tabs {
        setup.web.give_tools(*tab, &["draft_comment"]);
    }
    let answer = ask(&setup, call(&secret, tabs[0], "draft_comment", "{}"), cx);
    assert_eq!((answer.text.as_str(), answer.exit_code), (MAY_NOT_USE_THE_TAB, 1));
    let waiting = send(&setup, request_pattern(&secret, "https://allowed.example/*"), cx);
    answer_dialog(&setup, ConnectionChoice::AlwaysAllow, cx);
    waiting.try_recv().unwrap();

    let answer = ask(&setup, call(&secret, tabs[0], "draft_comment", r#"{"text":"hi"}"#), cx);
    assert_eq!(answer.text, r#"draft_comment got {"text":"hi"}"#);
    assert_eq!(answer.exit_code, 0);
    let calls = setup.web.calls(tabs[0]);
    assert!(calls.contains(&r#"call draft_comment at https://allowed.example/a with {"text":"hi"}"#.to_string()));
    for (request, expected) in [
        (call(&secret, tabs[1], "draft_comment", "{}"), MAY_NOT_USE_THE_TAB),
        (call(&secret, tabs[0], "draft_comment", "[1]"), "The arguments must be a JSON object."),
        (call(&secret, tabs[0], "no such", "{}"), "That page has no tool with that name."),
        (
            Request::CallPageTool {
                secret: secret.clone(),
                tab: "not a tab".into(),
                tool: "x".into(),
                arguments: "{}".into(),
            },
            NO_SUCH_TAB,
        ),
    ] {
        let answer = ask(&setup, request, cx);
        assert_eq!((answer.text.as_str(), answer.exit_code), (expected, 1));
    }
    let answer = ask(&setup, call(&secret, tabs[0], "missing_tool", "{}"), cx);
    assert!(answer.text.contains("no tool named missing_tool"), "{}", answer.text);

    // A tab that went elsewhere loses its tools, and may not be called.
    setup.web.set_url(tabs[0], "https://elsewhere.example/", cx);
    let answer = ask(&setup, call(&secret, tabs[0], "draft_comment", "{}"), cx);
    assert_eq!(answer.text, MAY_NOT_USE_THE_TAB);
    let listed = list_tabs(&setup, &secret, cx);
    assert!(listed.iter().all(|tab| tab.get("tools").is_none()), "{listed:?}");
}

#[gpui::test]
fn a_page_that_never_answers_is_given_up_on(cx: &mut TestAppContext) {
    let (setup, cx) = open_with_a_terminal(cx);
    let secret = secret_of_newest_shell(&setup, cx);
    let tab = open_tabs_at(&setup, &["https://allowed.example/"], cx)[0];
    setup.web.give_tools(tab, &["slow"]);
    let waiting = send(&setup, request_pattern(&secret, "https://allowed.example/*"), cx);
    answer_dialog(&setup, ConnectionChoice::AlwaysAllow, cx);
    waiting.try_recv().unwrap();
    setup.web.make_busy(tab);
    let waiting = send(&setup, call(&secret, tab, "slow", "{}"), cx);
    cx.executor().advance_clock(Duration::from_secs(10));
    cx.run_until_parked();
    assert!(waiting.try_recv().is_err(), "still waiting");
    cx.executor().advance_clock(Duration::from_secs(2));
    cx.run_until_parked();
    let answer = waiting.try_recv().unwrap();
    assert_eq!((answer.text.as_str(), answer.exit_code), ("the page is too busy to answer", 1));
}

#[gpui::test]
fn each_answer_of_the_dialog_gives_its_words_and_its_entry(cx: &mut TestAppContext) {
    let (setup, cx) = open_with_a_terminal(cx);
    let secret = secret_of_newest_shell(&setup, cx);
    let tab = open_tabs_at(&setup, &["http://localhost:3000/pull/42?tab=files#top"], cx)[0];

    // A tab's whole address, and the agent sees it without what it didn't have.
    let waiting = send(
        &setup,
        Request::RequestConnection {
            secret: secret.clone(),
            tab: Some(id(tab)),
            pattern: None,
        },
        cx,
    );
    let dialog = setup.connection_dialogs.borrow()[0].dialog.clone();
    assert_eq!(dialog.terminal_id, "main");
    assert_eq!(dialog.pattern, "http://localhost/pull/42");
    answer_dialog(&setup, ConnectionChoice::AllowForAWhile, cx);
    let answer = waiting.try_recv().unwrap();
    assert!(answer.text.starts_with("allowed for 5 minutes, until "), "{}", answer.text);
    assert!(answer.text.ends_with(": http://localhost/pull/42"), "{}", answer.text);
    let permissions = setup.folder.read(&find_permissions_file());
    assert!(permissions.contains("http://localhost/pull/42?tab=files"), "{permissions}");
    assert!(permissions.contains("forAWhile"), "{permissions}");

    // A while is asked about again; refusing leaves it as it was.
    let waiting = send(&setup, request_pattern(&secret, "http://localhost/*"), cx);
    answer_dialog(&setup, ConnectionChoice::DontAllow, cx);
    let answer = waiting.try_recv().unwrap();
    assert_eq!(answer.exit_code, 0);
    assert!(answer.text.starts_with("refused"), "{}", answer.text);

    let waiting = send(&setup, request_pattern(&secret, "http://localhost/*"), cx);
    answer_dialog(&setup, ConnectionChoice::AlwaysAllow, cx);
    assert_eq!(waiting.try_recv().unwrap().text, "always allowed: http://localhost/*");
    let shown = setup.connection_dialogs.borrow().len();
    // Already always allowed: no dialog.
    let answer = ask(&setup, request_pattern(&secret, "http://localhost/*"), cx);
    assert_eq!(answer.text, "already allowed: http://localhost/*");
    assert_eq!(setup.connection_dialogs.borrow().len(), shown);
}

/// Relative to the folder of the test.
fn find_permissions_file() -> String {
    "data/permissions.json".into()
}

#[gpui::test]
fn a_site_that_is_too_wide_is_refused_without_a_dialog(cx: &mut TestAppContext) {
    let (setup, cx) = open_with_a_terminal(cx);
    let secret = secret_of_newest_shell(&setup, cx);
    for (pattern, why) in [
        ("https://*/*", "every site"),
        ("https://*.com/*", "many people"),
        ("*://example.com/*", "not *://"),
        ("http://example.com/*", "only allowed for localhost"),
    ] {
        let answer = ask(&setup, request_pattern(&secret, pattern), cx);
        assert_eq!(answer.exit_code, 1);
        assert!(answer.text.starts_with("That pattern can't be allowed: "), "{}", answer.text);
        assert!(answer.text.contains(why), "{pattern}: {}", answer.text);
    }
    assert!(setup.connection_dialogs.borrow().is_empty());
    let answer = ask(
        &setup,
        Request::RequestConnection {
            secret: secret.clone(),
            tab: Some(id(TabId::new())),
            pattern: None,
        },
        cx,
    );
    assert_eq!(answer.text, NO_SUCH_TAB);
    let neither = Request::RequestConnection {
        secret,
        tab: None,
        pattern: None,
    };
    assert_eq!(ask(&setup, neither, cx).text, "Give either a tab or a pattern.");
}

#[gpui::test]
fn nobody_answering_for_60_seconds_closes_the_dialog_and_allows_nothing(cx: &mut TestAppContext) {
    let (setup, cx) = open_with_a_terminal(cx);
    let secret = secret_of_newest_shell(&setup, cx);
    let waiting = send(&setup, request_pattern(&secret, "https://github.com/*"), cx);
    assert_eq!(setup.connection_dialogs.borrow().len(), 1);
    cx.executor().advance_clock(Duration::from_secs(59));
    cx.run_until_parked();
    assert!(waiting.try_recv().is_err());
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    let answer = waiting.try_recv().unwrap();
    assert_eq!((answer.text.as_str(), answer.exit_code), (NO_ANSWER_IN_TIME, 1));
    assert!(setup.connection_dialogs.borrow()[0].is_closed.get());
    let permissions = setup.folder.read(&find_permissions_file());
    assert!(!permissions.contains("github"), "{permissions}");
    // It may ask again.
    let _waiting = send(&setup, request_pattern(&secret, "https://github.com/*"), cx);
    assert_eq!(setup.connection_dialogs.borrow().len(), 2);
}

#[gpui::test]
fn after_dont_ask_again_every_terminal_is_told_to_have_you_restart_describe(cx: &mut TestAppContext) {
    let (setup, cx) = open_with_layout_and_shortcuts(TWO_TERMINALS, SHORTCUTS_OF_TERMINALS, cx);
    let secrets: Vec<String> = setup
        .terminals
        .shells
        .borrow()
        .iter()
        .map(|shell| cx.update(|_, cx| shell.read(cx).secret.clone()))
        .collect();
    let tab = open_tabs_at(&setup, &["https://allowed.example/"], cx)[0];
    setup.web.give_tools(tab, &["still_works"]);
    let waiting = send(&setup, request_pattern(&secrets[0], "https://allowed.example/*"), cx);
    answer_dialog(&setup, ConnectionChoice::AlwaysAllow, cx);
    waiting.try_recv().unwrap();

    // The other terminal's question waits behind this one, and hears it too.
    let first = send(&setup, request_pattern(&secrets[0], "https://github.com/*"), cx);
    let second = send(&setup, request_pattern(&secrets[1], "https://github.com/*"), cx);
    let dialogs = setup.connection_dialogs.borrow().len();
    answer_dialog(&setup, ConnectionChoice::DontAskAgain, cx);
    for waiting in [first, second] {
        let answer = waiting.try_recv().unwrap();
        assert_eq!((answer.text.as_str(), answer.exit_code), (RESTART_TO_ASK_AGAIN, 1));
    }
    for secret in &secrets {
        let answer = ask(&setup, request_pattern(secret, "https://example.com/*"), cx);
        assert_eq!(answer.text, RESTART_TO_ASK_AGAIN);
    }
    assert_eq!(setup.connection_dialogs.borrow().len(), dialogs, "no dialog");
    // What was allowed still works.
    let answer = ask(&setup, call(&secrets[0], tab, "still_works", "{}"), cx);
    assert_eq!(answer.text, "still_works got {}");
}

#[gpui::test]
fn a_site_allowed_for_5_minutes_stops_working_when_they_are_over(cx: &mut TestAppContext) {
    let (setup, cx) = open_with_a_terminal(cx);
    let secret = secret_of_newest_shell(&setup, cx);
    let tab = open_tabs_at(&setup, &["https://allowed.example/"], cx)[0];
    setup.web.give_tools(tab, &["tool"]);
    let waiting = send(&setup, request_pattern(&secret, "https://allowed.example/*"), cx);
    answer_dialog(&setup, ConnectionChoice::AllowForAWhile, cx);
    waiting.try_recv().unwrap();
    assert!(cx.debug_bounds("site https://allowed.example/* of terminal main").is_some());
    assert_eq!(ask(&setup, call(&secret, tab, "tool", "{}"), cx).exit_code, 0);
    cx.executor().advance_clock(Duration::from_secs(5 * 60 + 1));
    cx.run_until_parked();
    let answer = ask(&setup, call(&secret, tab, "tool", "{}"), cx);
    assert_eq!((answer.text.as_str(), answer.exit_code), (TIME_RAN_OUT, 1));
    assert!(cx.debug_bounds("site https://allowed.example/* of terminal main").is_none());
}

#[gpui::test]
fn a_tab_past_a_certificate_warning_is_not_used_although_its_site_is_allowed(
    cx: &mut TestAppContext,
) {
    let (setup, cx) = open_with_a_terminal(cx);
    let secret = secret_of_newest_shell(&setup, cx);
    let tab = open_tabs_at(&setup, &["https://allowed.example/"], cx)[0];
    setup.web.give_tools(tab, &["tool"]);
    let waiting = send(&setup, request_pattern(&secret, "https://allowed.example/*"), cx);
    answer_dialog(&setup, ConnectionChoice::AlwaysAllow, cx);
    waiting.try_recv().unwrap();
    let untrusted = describe_certificate_with(Some(crate::tabs::CertificateProblem::Expired));
    setup.web.show_certificate(tab, "https://allowed.example/", Some(untrusted), cx);
    setup.web.give_tools(tab, &["tool"]);
    let answer = ask(&setup, call(&secret, tab, "tool", "{}"), cx);
    assert_eq!(
        (answer.text.as_str(), answer.exit_code),
        (crate::page_tools_for_terminals::CERTIFICATE_CAN_NOT_BE_TRUSTED, 1)
    );
    let listed = list_tabs(&setup, &secret, cx);
    let listed_tab = listed.iter().find(|listed| listed["id"] == id(tab)).unwrap();
    assert_eq!(listed_tab["mayUse"], false);
    assert!(listed_tab.get("tools").is_none());
    assert_eq!(listed_tab["url"], "https://allowed.example/");

    let trusted = describe_certificate_with(None);
    setup.web.show_certificate(tab, "https://allowed.example/", Some(trusted), cx);
    setup.web.give_tools(tab, &["tool"]);
    assert_eq!(ask(&setup, call(&secret, tab, "tool", "{}"), cx).exit_code, 0);
}

#[gpui::test]
fn a_question_waits_for_the_one_on_screen_and_then_gets_its_own_60_seconds(
    cx: &mut TestAppContext,
) {
    let (setup, cx) = open_with_layout_and_shortcuts(TWO_TERMINALS, SHORTCUTS_OF_TERMINALS, cx);
    let secrets: Vec<String> = setup
        .terminals
        .shells
        .borrow()
        .iter()
        .map(|shell| cx.update(|_, cx| shell.read(cx).secret.clone()))
        .collect();
    let first = send(&setup, request_pattern(&secrets[0], "https://github.com/*"), cx);
    let second = send(&setup, request_pattern(&secrets[1], "https://example.com/*"), cx);
    // Only one dialog, so that macOS never queues one out of sight.
    assert_eq!(setup.connection_dialogs.borrow().len(), 1);
    cx.executor().advance_clock(Duration::from_secs(50));
    cx.run_until_parked();
    answer_dialog(&setup, ConnectionChoice::AlwaysAllow, cx);
    assert_eq!(first.try_recv().unwrap().text, "always allowed: https://github.com/*");
    let dialogs = setup.connection_dialogs.borrow();
    assert_eq!(dialogs.len(), 2);
    assert_eq!(dialogs[1].dialog.terminal_id, "other");
    assert_eq!(dialogs[1].dialog.pattern, "https://example.com/*");
    drop(dialogs);
    // Its 60 seconds began when it was shown.
    cx.executor().advance_clock(Duration::from_secs(59));
    cx.run_until_parked();
    assert!(second.try_recv().is_err());
    answer_dialog(&setup, ConnectionChoice::AllowForAWhile, cx);
    let answer = second.try_recv().unwrap();
    assert!(answer.text.starts_with("allowed for 5 minutes"), "{}", answer.text);

    // Behind 5 questions that nobody answers, one gives up after 4 minutes in line.
    let ahead: Vec<_> = (0..5)
        .map(|number| send(&setup, request_pattern(&secrets[0], &format!("https://site{number}.example/*")), cx))
        .collect();
    let behind = send(&setup, request_pattern(&secrets[1], "https://behind.example/*"), cx);
    for _ in 0..4 {
        cx.executor().advance_clock(Duration::from_secs(60));
        cx.run_until_parked();
    }
    let answer = behind.try_recv().unwrap();
    assert_eq!((answer.text.as_str(), answer.exit_code), (WAITED_TOO_LONG_FOR_THE_USER, 1));
    cx.executor().advance_clock(Duration::from_secs(60));
    cx.run_until_parked();
    for waiting in ahead {
        assert_eq!(waiting.try_recv().unwrap().text, NO_ANSWER_IN_TIME);
    }
    let shown = setup.connection_dialogs.borrow();
    assert!(shown.iter().all(|dialog| dialog.dialog.pattern != "https://behind.example/*"));
    assert!(shown.iter().all(|dialog| dialog.is_closed.get() || dialog.answer.borrow().is_none()));
}

const SKILL_OF_PULL_REQUESTS: &str =
    "---\nname: review-pull-request\ndescription: For pull requests on code.example.\n---\n\n# Review\n\nUse the tools.\n";

/// A site mod `reviews` for `https://code.example/*`, with the skill `review-pull-request`.
fn write_mod_with_a_skill(folder: &TemporaryFolder, name: &str, skill: &str, skill_text: &str) {
    let mod_folder = format!("setup/configs/test/mods/{name}");
    folder.write(&format!("{mod_folder}/mod.json"), r#"{ "type": "site", "title": "Reviews" }"#);
    folder.write(
        &format!("{mod_folder}/manifest.json"),
        r#"{ "manifest_version": 3, "name": "Reviews", "version": "1",
             "content_scripts": [{ "matches": ["https://code.example/*"], "js": ["tools.js"], "world": "MAIN" }] }"#,
    );
    folder.write(&format!("{mod_folder}/tools.js"), "");
    folder.write(&format!("{mod_folder}/skills/{skill}/SKILL.md"), skill_text);
}

fn open_with_a_skill(cx: &mut TestAppContext) -> (Setup, &mut VisualTestContext) {
    let folder = TemporaryFolder::new();
    folder.write("setup/configs/test/layout.json", TERMINAL_AT_THE_RIGHT);
    folder.write("setup/configs/test/shortcuts.json", SHORTCUTS_OF_TERMINALS);
    write_mod_with_a_skill(&folder, "reviews", "review-pull-request", SKILL_OF_PULL_REQUESTS);
    open_in(folder, cx)
}

fn names_of_skills(tab: &Value) -> Vec<&str> {
    let skills = tab["skills"].as_array().map(Vec::as_slice).unwrap_or_default();
    skills.iter().map(|skill| skill["name"].as_str().unwrap()).collect()
}

fn read_skill(secret: &str, name: &str, with_the_tab_on_screen: bool) -> Request {
    Request::ReadSkill {
        secret: secret.into(),
        name: name.into(),
        with_the_tab_on_screen,
    }
}

#[gpui::test]
fn a_tab_lists_the_skill_of_its_site_and_the_agent_reads_it_without_a_connection(cx: &mut TestAppContext) {
    let (setup, cx) = open_with_a_skill(cx);
    let secret = secret_of_newest_shell(&setup, cx);
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 0, "{text}");
    assert!(text.contains("skills for agents (review-pull-request)"), "{text}");
    let copy = setup.web.site_mods.running.borrow()["reviews"].folder.clone();
    assert!(!copy.join("skills").exists() && copy.join("tools.js").exists());

    let tabs = open_tabs_at(&setup, &["https://other.example/", "https://code.example/a/pull/1?token=x#y"], cx);
    let listed = list_tabs(&setup, &secret, cx);
    // Not allowed yet, and still listed with its skill.
    assert_eq!(listed[0]["id"], id(tabs[1]));
    assert_eq!(listed[0]["mayUse"], false);
    assert_eq!(names_of_skills(&listed[0]), ["review-pull-request"]);
    assert_eq!(listed[0]["skills"][0]["description"], "For pull requests on code.example.");
    assert_eq!(listed[0]["aboutSkills"], A_TAB_WITH_A_SKILL);
    assert_eq!(listed[1]["id"], id(tabs[0]));
    assert!(listed[1].get("skills").is_none() && listed[1].get("aboutSkills").is_none());

    let answer = ask(&setup, read_skill(&secret, "review-pull-request", false), cx);
    assert_eq!(answer.exit_code, 0, "{}", answer.text);
    assert_eq!(
        answer.text,
        "From the user's own mod `reviews`, in their Describe setup folder.\n\n# Review\n\nUse the tools."
    );
    let answer = ask(&setup, read_skill(&secret, "review-pull-request", true), cx);
    assert!(answer.text.contains(&format!("The tab on screen now: ID {}, address https://code.example/a/pull/1,", id(tabs[1]))), "{}", answer.text);
    assert!(answer.text.contains("It is one of this skill's sites.") && answer.text.contains("ask with request_connection"), "{}", answer.text);
    assert!(!answer.text.contains("token"), "{}", answer.text);
    let answer = ask(&setup, read_skill(&secret, "nothing", false), cx);
    assert_eq!((answer.text.as_str(), answer.exit_code), (NO_SUCH_SKILL, 1));
    let answer = ask(&setup, Request::ListSkills { secret: secret.clone() }, cx);
    let skills: Value = serde_json::from_str(&answer.text).unwrap();
    assert_eq!(skills["skills"][0]["name"], "review-pull-request");

    // No secret, no skill.
    for request in [read_skill("", "review-pull-request", false), Request::ListSkills { secret: "wrong".into() }] {
        let answer = ask(&setup, request, cx);
        assert_eq!(answer.exit_code, 1);
        assert!(!answer.text.contains("Review"), "{}", answer.text);
    }

    // The page changes its address without loading: the skill follows the address.
    setup.web.set_url(tabs[1], "https://elsewhere.example/", cx);
    assert!(list_tabs(&setup, &secret, cx)[0].get("skills").is_none());
    let answer = ask(&setup, read_skill(&secret, "review-pull-request", true), cx);
    assert!(answer.text.contains("It is not one of this skill's sites"), "{}", answer.text);
    setup.web.set_url(tabs[1], "https://code.example/b", cx);
    assert_eq!(names_of_skills(&list_tabs(&setup, &secret, cx)[0]), ["review-pull-request"]);
}

#[gpui::test]
fn a_saved_skill_is_read_anew_and_a_mod_turned_off_has_none(cx: &mut TestAppContext) {
    let (setup, cx) = open_with_a_skill(cx);
    let secret = secret_of_newest_shell(&setup, cx);
    let skill_file = "setup/configs/test/mods/reviews/skills/review-pull-request/SKILL.md";
    setup.folder.write(skill_file, &SKILL_OF_PULL_REQUESTS.replace("Use the tools.", "Changed."));
    wait_until_saves_are_noticed(cx);
    let answer = ask(&setup, read_skill(&secret, "review-pull-request", false), cx);
    assert!(answer.text.ends_with("Changed."), "{}", answer.text);

    // A mistake: the mod is refused, and its version before keeps its skill.
    setup.folder.write(skill_file, "---\nname: wrong\ndescription: d\n---\n");
    wait_until_saves_are_noticed(cx);
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 1);
    assert!(text.contains("its name is \"wrong\", but its folder is \"review-pull-request\""), "{text}");
    assert!(text.contains(&Path::new(skill_file).file_name().unwrap().to_string_lossy().to_string()), "{text}");
    let answer = ask(&setup, read_skill(&secret, "review-pull-request", false), cx);
    assert!(answer.text.ends_with("Changed."), "{}", answer.text);

    setup.folder.write(skill_file, SKILL_OF_PULL_REQUESTS);
    setup.folder.write(
        "setup/configs/test/mods/reviews/mod.json",
        r#"{ "type": "site", "title": "Reviews", "enabled": false }"#,
    );
    wait_until_saves_are_noticed(cx);
    open_tabs_at(&setup, &["https://code.example/a"], cx);
    assert!(list_tabs(&setup, &secret, cx)[0].get("skills").is_none());
    let answer = ask(&setup, read_skill(&secret, "review-pull-request", false), cx);
    assert_eq!(answer.text, NO_SUCH_SKILL);
}

#[gpui::test]
fn two_mods_can_not_have_a_skill_with_the_same_name(cx: &mut TestAppContext) {
    let folder = TemporaryFolder::new();
    folder.write("setup/configs/test/layout.json", TERMINAL_AT_THE_RIGHT);
    write_mod_with_a_skill(&folder, "reviews", "review-pull-request", SKILL_OF_PULL_REQUESTS);
    write_mod_with_a_skill(&folder, "second", "review-pull-request", SKILL_OF_PULL_REQUESTS);
    let (setup, cx) = open_in(folder, cx);
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 1, "{text}");
    assert!(text.contains("has a skill called \"review-pull-request\" too"), "{text}");
    let secret = secret_of_newest_shell(&setup, cx);
    let answer = ask(&setup, Request::ListSkills { secret }, cx);
    let skills: Value = serde_json::from_str(&answer.text).unwrap();
    assert_eq!(skills["skills"].as_array().unwrap().len(), 1);
}


#[gpui::test]
fn a_mod_refused_for_a_skill_name_runs_once_the_other_mod_is_off(cx: &mut TestAppContext) {
    let folder = TemporaryFolder::new();
    folder.write("setup/configs/test/layout.json", TERMINAL_AT_THE_RIGHT);
    write_mod_with_a_skill(&folder, "reviews", "review-pull-request", SKILL_OF_PULL_REQUESTS);
    write_mod_with_a_skill(&folder, "second", "review-pull-request", SKILL_OF_PULL_REQUESTS);
    let (setup, cx) = open_in(folder, cx);
    let running: Vec<String> = setup.web.site_mods.running.borrow().keys().cloned().collect();
    assert_eq!(running.len(), 1, "{running:?}");
    let (winner, loser) = match running[0].as_str() {
        "reviews" => ("reviews", "second"),
        _ => ("second", "reviews"),
    };
    setup.folder.write(
        &format!("setup/configs/test/mods/{winner}/mod.json"),
        r#"{ "type": "site", "title": "Reviews", "enabled": false }"#,
    );
    wait_until_saves_are_noticed(cx);
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 0, "{text}");
    assert!(setup.web.site_mods.running.borrow().contains_key(loser));
    let secret = secret_of_newest_shell(&setup, cx);
    let answer = ask(&setup, read_skill(&secret, "review-pull-request", false), cx);
    assert!(answer.text.contains(&format!("mod `{loser}`")), "{}", answer.text);
}
