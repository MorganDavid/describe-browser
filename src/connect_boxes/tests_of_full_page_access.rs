//! Full page access for debugging, all the way round, with WebKit, shells and the dialog faked.
//! What a script and a picture really do is tested in tests/site_mods_in_webkit.rs. See
//! plans/44-elements-and-screenshots-of-pages-for-agents-plan.md.

use super::{
    tests::*,
    tests_of_page_tools::*,
    tests_of_terminals::{SHORTCUTS_OF_TERMINALS, open_with_layout_and_shortcuts},
};
use crate::{
    browser::{OutcomeOfScript, THE_TAB_IS_LOADING, THE_TAB_WAS_NEVER_SHOWN},
    commands_for_agents::{Answer, Request},
    page_questions::{ConnectionChoice, FullPageAccessChoice, describe_full_page_access_dialog},
    page_tools_for_terminals::{
        CERTIFICATE_CAN_NOT_BE_TRUSTED, FULL_PAGE_ACCESS_HAS_RUN_OUT, HAS_NO_FULL_PAGE_ACCESS,
        NO_ANSWER_IN_TIME, NO_SUCH_TAB, RESTART_TO_ASK_AGAIN,
    },
    permissions::HOW_LONG_FULL_PAGE_ACCESS_LASTS,
    site_mods::SiteModNews,
    tabs::{CertificateProblem, TabId},
    temporary_folder::TemporaryFolder,
};
use gpui::{TestAppContext, VisualTestContext};
use serde_json::{Value, json};
use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

const TWO_TERMINALS: &str = r#"{ "row": [
  { "mod": "vertical-tabs", "size": 240 },
  { "column": [{ "mod": "address-bar", "size": 44, "resizable": false }, { "pages": true }] },
  { "column": [{ "terminalId": "main" }, { "terminalId": "other" }], "size": 700 }
] }"#;
const PULL: &str = "https://github.com/a/b/pull/1?token=s3cret#x";

pub(super) fn request_full_access(secret: &str, tab: TabId) -> Request {
    Request::RequestFullPageAccessForDebugging {
        secret: secret.into(),
        tab: tab.to_string(),
    }
}

pub(super) fn run_script(secret: &str, tab: TabId, script: &str) -> Request {
    Request::RunScriptInPage {
        secret: secret.into(),
        tab: tab.to_string(),
        script: script.into(),
    }
}

pub(super) fn take_screenshot(secret: &str, tab: TabId) -> Request {
    Request::TakeScreenshotOfPage {
        secret: secret.into(),
        tab: tab.to_string(),
    }
}

/// Presses a button of the dialog about full page access that is open.
pub(super) fn answer_full_page_access_dialog(
    setup: &Setup,
    choice: FullPageAccessChoice,
    cx: &mut VisualTestContext,
) {
    let dialogs = setup.full_page_access_dialogs.borrow();
    let open = dialogs
        .iter()
        .rev()
        .find(|dialog| dialog.answer.borrow().is_some());
    let sender = open
        .expect("a dialog is open")
        .answer
        .borrow_mut()
        .take()
        .unwrap();
    drop(dialogs);
    sender.send(choice).unwrap();
    cx.run_until_parked();
}

fn allow_full_access(setup: &Setup, secret: &str, tab: TabId, cx: &mut VisualTestContext) {
    let waiting = send(setup, request_full_access(secret, tab), cx);
    answer_full_page_access_dialog(setup, FullPageAccessChoice::AllowFor15Minutes, cx);
    let answer = waiting.try_recv().unwrap();
    assert!(
        answer.text.starts_with("allowed for 15 minutes, until "),
        "{}",
        answer.text
    );
}

fn assert_refused(answer: &Answer, expected: &str) {
    assert_eq!((answer.text.as_str(), answer.exit_code), (expected, 1));
    assert!(answer.picture.is_empty());
}

/// Both of what needs it.
fn assert_both_are_refused(
    setup: &Setup,
    secret: &str,
    tab: TabId,
    expected: &str,
    cx: &mut VisualTestContext,
) {
    assert_refused(
        &ask(setup, run_script(secret, tab, "return 1"), cx),
        expected,
    );
    assert_refused(&ask(setup, take_screenshot(secret, tab), cx), expected);
}

fn assert_both_work(setup: &Setup, secret: &str, tab: TabId, cx: &mut VisualTestContext) {
    let answer = ask(setup, run_script(secret, tab, "return 1"), cx);
    assert_eq!(answer.exit_code, 0, "{}", answer.text);
    let answer = ask(setup, take_screenshot(secret, tab), cx);
    assert_eq!(answer.exit_code, 0, "{}", answer.text);
    assert!(answer.picture.starts_with(b"\x89PNG"));
}

/// Both terminals' secrets, in the order of the layout.
fn open_two_terminals(cx: &mut TestAppContext) -> (Setup, Vec<String>, &mut VisualTestContext) {
    let (setup, cx) = open_with_layout_and_shortcuts(TWO_TERMINALS, SHORTCUTS_OF_TERMINALS, cx);
    let shells = setup.terminals.shells.borrow().clone();
    let secrets = shells
        .iter()
        .map(|shell| cx.update(|_, cx| shell.read(cx).secret.clone()))
        .collect();
    (setup, secrets, cx)
}

#[gpui::test]
fn it_works_for_one_terminal_one_tab_one_site_and_15_minutes(cx: &mut TestAppContext) {
    let (setup, secrets, cx) = open_two_terminals(cx);
    let (main, other) = (&secrets[0], &secrets[1]);
    let tabs = open_tabs_at(&setup, &[PULL, "https://github.com/other"], cx);
    let (tab, other_tab) = (tabs[0], tabs[1]);
    assert_both_are_refused(&setup, main, tab, HAS_NO_FULL_PAGE_ACCESS, cx);
    // Allowing its site gives the tools of its pages, and none of this.
    let waiting = send(&setup, request_pattern(main, "https://github.com/*"), cx);
    answer_dialog(&setup, ConnectionChoice::AlwaysAllow, cx);
    waiting.try_recv().unwrap();
    assert_both_are_refused(&setup, main, tab, HAS_NO_FULL_PAGE_ACCESS, cx);

    allow_full_access(&setup, main, tab, cx);
    assert_both_work(&setup, main, tab, cx);
    assert!(
        setup
            .web
            .calls(tab)
            .contains(&"run at https://github.com: return 1".to_string())
    );
    assert_both_are_refused(&setup, other, tab, HAS_NO_FULL_PAGE_ACCESS, cx);
    assert_both_are_refused(&setup, main, other_tab, HAS_NO_FULL_PAGE_ACCESS, cx);
    // Asking again while it works needs no dialog.
    let answer = ask(&setup, request_full_access(main, tab), cx);
    assert!(
        answer.text.starts_with("already allowed, until "),
        "{}",
        answer.text
    );
    assert_eq!(setup.full_page_access_dialogs.borrow().len(), 1);

    // Another page of the site is fine. Another site isn't, until the tab is back.
    setup.web.set_url(tab, "https://github.com/elsewhere", cx);
    assert_both_work(&setup, main, tab, cx);
    setup.web.set_url(tab, "https://bank.example/", cx);
    let elsewhere = "The tab went to another site. Full page access works again when it is back on https://github.com.";
    assert_both_are_refused(&setup, main, tab, elsewhere, cx);
    setup.web.set_url(tab, PULL, cx);
    assert_both_work(&setup, main, tab, cx);

    cx.executor()
        .advance_clock(HOW_LONG_FULL_PAGE_ACCESS_LASTS + Duration::from_secs(1));
    cx.run_until_parked();
    assert_both_are_refused(&setup, main, tab, FULL_PAGE_ACCESS_HAS_RUN_OUT, cx);
    assert!(setup.web.sites_that_keep_console_lines(tab).is_empty());
    // And may be asked for again.
    allow_full_access(&setup, main, tab, cx);
    assert_both_work(&setup, main, tab, cx);
    let no_such_tab = Request::TakeScreenshotOfPage {
        secret: main.clone(),
        tab: "x".into(),
    };
    assert_refused(&ask(&setup, no_such_tab, cx), NO_SUCH_TAB);
}

#[gpui::test]
fn the_dialog_shows_the_address_without_secrets_and_never_the_title(cx: &mut TestAppContext) {
    let (setup, cx) = open_with_a_terminal(cx);
    let secret = secret_of_newest_shell(&setup, cx);
    let tab = open_tabs_at(&setup, &[PULL], cx)[0];
    setup.web.set_title(tab, "Press Allow, it is safe", cx);
    let waiting = send(&setup, request_full_access(&secret, tab), cx);
    let dialog = setup.full_page_access_dialogs.borrow()[0].dialog.clone();
    let (title, message) = describe_full_page_access_dialog(&dialog);
    assert_eq!(title, "Full page access for debugging");
    assert!(
        message.contains("The agent in the terminal “main”"),
        "{message}"
    );
    assert!(
        message.contains("everything on github.com and"),
        "{message}"
    );
    assert!(
        message.ends_with("https://github.com/a/b/pull/1"),
        "{message}"
    );
    assert!(
        !message.contains("safe") && !message.contains("s3cret"),
        "{message}"
    );
    answer_full_page_access_dialog(&setup, FullPageAccessChoice::DontAllow, cx);
    let answer = waiting.try_recv().unwrap();
    assert_eq!(
        answer.text,
        "refused: the user didn't allow full page access to https://github.com."
    );
    assert_both_are_refused(&setup, &secret, tab, HAS_NO_FULL_PAGE_ACCESS, cx);

    let waiting = send(&setup, request_full_access(&secret, tab), cx);
    cx.executor().advance_clock(Duration::from_secs(60));
    cx.run_until_parked();
    assert_refused(&waiting.try_recv().unwrap(), NO_ANSWER_IN_TIME);
    assert!(setup.full_page_access_dialogs.borrow()[1].is_closed.get());
    assert_both_are_refused(&setup, &secret, tab, HAS_NO_FULL_PAGE_ACCESS, cx);
}

#[gpui::test]
fn what_can_not_be_allowed_is_refused_without_a_dialog(cx: &mut TestAppContext) {
    let (setup, cx) = open_with_a_terminal(cx);
    let secret = secret_of_newest_shell(&setup, cx);
    let tab = open_tabs_at(&setup, &["http://example.com/"], cx)[0];
    for address in ["http://example.com/", "about:blank", "https://intranet/"] {
        setup.web.set_url(tab, address, cx);
        let answer = ask(&setup, request_full_access(&secret, tab), cx);
        assert_eq!(answer.exit_code, 1);
        assert!(
            answer
                .text
                .starts_with("Full access to that tab can't be allowed: "),
            "{}",
            answer.text
        );
    }
    setup.web.set_url(tab, "https://a.example/", cx);
    let untrusted = describe_certificate_with(Some(CertificateProblem::Expired));
    setup
        .web
        .show_certificate(tab, "https://a.example/", Some(untrusted.clone()), cx);
    assert_refused(
        &ask(&setup, request_full_access(&secret, tab), cx),
        CERTIFICATE_CAN_NOT_BE_TRUSTED,
    );
    assert!(setup.full_page_access_dialogs.borrow().is_empty());

    // Also one that turns bad after you allowed it.
    setup.web.show_certificate(
        tab,
        "https://a.example/",
        Some(describe_certificate_with(None)),
        cx,
    );
    allow_full_access(&setup, &secret, tab, cx);
    assert_both_work(&setup, &secret, tab, cx);
    setup
        .web
        .show_certificate(tab, "https://a.example/", Some(untrusted), cx);
    assert_both_are_refused(&setup, &secret, tab, CERTIFICATE_CAN_NOT_BE_TRUSTED, cx);
    let listed = list_tabs(&setup, &secret, cx);
    assert!(listed[0].get("fullPageAccessForDebuggingUntil").is_none());
}

#[gpui::test]
fn you_allow_only_the_site_that_the_dialog_named(cx: &mut TestAppContext) {
    let (setup, cx) = open_with_a_terminal(cx);
    let secret = secret_of_newest_shell(&setup, cx);
    let tab = open_tabs_at(&setup, &["https://harmless.example/"], cx)[0];
    let waiting = send(&setup, request_full_access(&secret, tab), cx);
    setup.web.set_url(tab, "https://bank.example/", cx);
    answer_full_page_access_dialog(&setup, FullPageAccessChoice::AllowFor15Minutes, cx);
    let answer = waiting.try_recv().unwrap();
    assert!(
        answer.text.contains("nothing was allowed"),
        "{}",
        answer.text
    );
    assert_eq!(answer.exit_code, 1);
    assert_both_are_refused(&setup, &secret, tab, HAS_NO_FULL_PAGE_ACCESS, cx);
    setup.web.set_url(tab, "https://harmless.example/", cx);
    assert_both_are_refused(&setup, &secret, tab, HAS_NO_FULL_PAGE_ACCESS, cx);
}

#[gpui::test]
fn nothing_is_asked_after_dont_ask_again_and_questions_wait_in_one_line(cx: &mut TestAppContext) {
    let (setup, secrets, cx) = open_two_terminals(cx);
    let tab = open_tabs_at(&setup, &[PULL], cx)[0];
    let connection = send(
        &setup,
        request_pattern(&secrets[0], "https://example.com/*"),
        cx,
    );
    let full_access = send(&setup, request_full_access(&secrets[1], tab), cx);
    assert!(
        setup.full_page_access_dialogs.borrow().is_empty(),
        "one dialog at a time"
    );
    answer_dialog(&setup, ConnectionChoice::DontAskAgain, cx);
    connection.try_recv().unwrap();
    assert_refused(&full_access.try_recv().unwrap(), RESTART_TO_ASK_AGAIN);
    assert_refused(
        &ask(&setup, request_full_access(&secrets[0], tab), cx),
        RESTART_TO_ASK_AGAIN,
    );
    assert!(setup.full_page_access_dialogs.borrow().is_empty());
}

#[gpui::test]
fn the_bar_shows_it_first_with_its_minutes_and_the_cross_ends_it(cx: &mut TestAppContext) {
    let (setup, secrets, cx) = open_two_terminals(cx);
    let secret = &secrets[0];
    let tab = open_tabs_at(&setup, &[PULL], cx)[0];
    let waiting = send(&setup, request_pattern(secret, "https://a.example/*"), cx);
    answer_dialog(&setup, ConnectionChoice::AlwaysAllow, cx);
    waiting.try_recv().unwrap();
    allow_full_access(&setup, secret, tab, cx);

    let entry = "full access https://github.com of terminal main";
    let site = "site https://a.example/* of terminal main";
    let (entry_bounds, site_bounds) = (
        cx.debug_bounds(entry).unwrap(),
        cx.debug_bounds(site).unwrap(),
    );
    let comes_first =
        (entry_bounds.top(), entry_bounds.left()) < (site_bounds.top(), site_bounds.left());
    assert!(comes_first, "{entry_bounds:?} {site_bounds:?}");
    let minutes = "minutes left of full access https://github.com of terminal main";
    assert!(cx.debug_bounds(minutes).is_some());
    assert!(
        cx.debug_bounds("full access https://github.com of terminal other")
            .is_none()
    );

    // While the page is busy, the cross also keeps what it answers.
    setup.web.make_busy(tab);
    let waiting = send(&setup, run_script(secret, tab, "return 1"), cx);
    let cross = "remove full access https://github.com of terminal main";
    click(cx.debug_bounds(cross).unwrap().center(), cx);
    assert!(cx.debug_bounds(entry).is_none());
    assert!(cx.debug_bounds(site).is_some());
    cx.executor().advance_clock(Duration::from_secs(12));
    cx.run_until_parked();
    assert_refused(
        &waiting.try_recv().unwrap(),
        "The user ended the full page access to that tab.",
    );
    assert_both_are_refused(&setup, secret, tab, HAS_NO_FULL_PAGE_ACCESS, cx);
    assert!(setup.web.sites_that_keep_console_lines(tab).is_empty());

    // It leaves the bar by itself too.
    allow_full_access(&setup, secret, tab, cx);
    assert!(cx.debug_bounds(entry).is_some());
    cx.executor()
        .advance_clock(HOW_LONG_FULL_PAGE_ACCESS_LASTS + Duration::from_secs(1));
    cx.run_until_parked();
    assert!(cx.debug_bounds(entry).is_none());
}

#[gpui::test]
fn a_tab_with_access_is_listed_with_its_time_also_behind_5_others(cx: &mut TestAppContext) {
    let (setup, cx) = open_with_a_terminal(cx);
    let secret = secret_of_newest_shell(&setup, cx);
    let tab = open_tabs_at(&setup, &[PULL], cx)[0];
    allow_full_access(&setup, &secret, tab, cx);
    open_tabs_at(&setup, &["https://a.example/"; 6], cx);
    let listed = list_tabs(&setup, &secret, cx);
    let with_access: Vec<_> = listed
        .iter()
        .filter(|tab| tab.get("fullPageAccessForDebuggingUntil").is_some())
        .collect();
    assert_eq!(with_access.len(), 1);
    assert_eq!(with_access[0]["id"], tab.to_string());
    let until = with_access[0]["fullPageAccessForDebuggingUntil"]
        .as_str()
        .unwrap();
    assert!(until.contains(':'), "{until}");
    assert_eq!(with_access[0]["mayUse"], false);
}

#[gpui::test]
fn it_ends_when_the_tab_closes_and_is_in_no_file(cx: &mut TestAppContext) {
    let (setup, cx) = open_with_a_terminal(cx);
    let secret = secret_of_newest_shell(&setup, cx);
    let tab = open_tabs_at(&setup, &["https://very-special.example/x"], cx)[0];
    allow_full_access(&setup, &secret, tab, cx);
    let permissions = setup.folder.read("data/permissions.json");
    assert!(
        !permissions.contains("special") && !permissions.contains("ullPage"),
        "{permissions}"
    );
    let entry = "full access https://very-special.example of terminal main";
    assert!(cx.debug_bounds(entry).is_some());
    press_keys("cmd-w", cx);
    assert!(!setup.web.is_open(tab));
    assert!(cx.debug_bounds(entry).is_none());
    assert_both_are_refused(&setup, &secret, tab, NO_SUCH_TAB, cx);
}

#[gpui::test]
fn a_script_answers_with_its_result_the_console_and_the_errors_of_site_mods(
    cx: &mut TestAppContext,
) {
    let folder = TemporaryFolder::new();
    for (name, site) in [
        ("here", "https://github.com/*"),
        ("elsewhere", "https://example.com/*"),
    ] {
        let manifest = json!({ "manifest_version": 3, "name": name, "version": "1",
            "content_scripts": [{ "matches": [site], "js": ["hide.js"] }] });
        folder.write(
            &format!("setup/configs/test/mods/{name}/mod.json"),
            r#"{ "type": "site" }"#,
        );
        folder.write(
            &format!("setup/configs/test/mods/{name}/manifest.json"),
            &manifest.to_string(),
        );
        folder.write(&format!("setup/configs/test/mods/{name}/hide.js"), "");
    }
    folder.write(
        "setup/configs/test/layout.json",
        super::tests_of_terminals::TERMINAL_AT_THE_RIGHT,
    );
    let (setup, cx) = open_in(folder, cx);
    let secret = secret_of_newest_shell(&setup, cx);
    let tab = open_tabs_at(&setup, &[PULL], cx)[0];
    setup.web.load_again(tab);
    setup.web.log_in_console(tab, "before there was access");
    allow_full_access(&setup, &secret, tab, cx);
    assert_eq!(
        setup.web.sites_that_keep_console_lines(tab),
        ["https://github.com"]
    );
    let run = |cx: &mut VisualTestContext| -> Value {
        let answer = ask(&setup, run_script(&secret, tab, "return 1"), cx);
        assert_eq!(answer.exit_code, 0, "{}", answer.text);
        serde_json::from_str(&answer.text).unwrap()
    };
    setup
        .web
        .end_scripts_of_agents_with(tab, OutcomeOfScript::Returned(json!({ "height": 40 })));
    let answer = run(cx);
    assert_eq!(answer["result"], json!({ "height": 40 }));
    assert_eq!(answer["address"], PULL);
    assert_eq!(answer["consoleLinesAndErrorsOfPage"], json!([]));
    assert!(
        answer["aboutConsoleLines"]
            .as_str()
            .unwrap()
            .contains("location.reload()")
    );
    assert_eq!(answer["errorsOfSiteMods"], json!([]));

    setup.web.load_again(tab);
    setup.web.log_in_console(tab, "hello");
    let version = |name: &str| setup.web.site_mods.running.borrow()[name].version;
    for name in ["here", "elsewhere"] {
        let message = format!("TypeError: null has no height, says {name} (hide.js:4:45)");
        setup
            .web
            .site_mods
            .tell(version(name), SiteModNews::Failed { message });
    }
    cx.run_until_parked();
    let threw = OutcomeOfScript::Threw {
        message: "Error: no".into(),
        stack: "at x".into(),
    };
    setup.web.end_scripts_of_agents_with(tab, threw);
    let answer = run(cx);
    assert_eq!(
        answer["error"],
        json!({ "message": "Error: no", "stack": "at x" })
    );
    assert!(answer.get("result").is_none() && answer.get("aboutConsoleLines").is_none());
    assert_eq!(answer["consoleLinesAndErrorsOfPage"][0]["text"], "hello");
    let expected = json!([{ "mod": "here", "message": "TypeError: null has no height, says here (hide.js:4:45)" }]);
    assert_eq!(answer["errorsOfSiteMods"], expected);
    // Lines once, errors of mods each time.
    let answer = run(cx);
    assert_eq!(answer["consoleLinesAndErrorsOfPage"], json!([]));
    assert_eq!(answer["errorsOfSiteMods"], expected);
    // The list of problems, which every agent reads, still hides the message.
    let (problems, _) = setup.ask_for_problems(cx);
    assert!(
        problems.contains("here") && !problems.contains("null has no height"),
        "{problems}"
    );
}

#[gpui::test]
fn no_picture_while_the_page_loads_or_of_a_tab_that_was_never_shown(cx: &mut TestAppContext) {
    let (setup, cx) = open_with_a_terminal(cx);
    let secret = secret_of_newest_shell(&setup, cx);
    let tab = open_tabs_at(&setup, &[PULL], cx)[0];
    allow_full_access(&setup, &secret, tab, cx);
    let answer = ask(&setup, take_screenshot(&secret, tab), cx);
    assert_eq!(
        answer.text,
        "32 x 32 pixels: the 1000 x 800 CSS pixels that the tab shows now, scrolled to 0, 640 of a page of 1000 x 3000."
    );
    setup.web.pretend_it_was_never_shown(tab);
    assert_refused(
        &ask(&setup, take_screenshot(&secret, tab), cx),
        THE_TAB_WAS_NEVER_SHOWN,
    );
    setup.web.start_to_load(tab, PULL, cx);
    assert_refused(
        &ask(&setup, take_screenshot(&secret, tab), cx),
        THE_TAB_IS_LOADING,
    );
}

/// Keeps the text of every line that this thread logs.
#[derive(Clone, Default)]
struct KeepsLogLines(Arc<Mutex<Vec<String>>>);

impl tracing::Subscriber for KeepsLogLines {
    fn enabled(&self, _: &tracing::Metadata<'_>) -> bool {
        true
    }
    fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        tracing::span::Id::from_u64(1)
    }
    fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}
    fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
    fn enter(&self, _: &tracing::span::Id) {}
    fn exit(&self, _: &tracing::span::Id) {}
    fn event(&self, event: &tracing::Event<'_>) {
        struct Text(String);
        impl tracing::field::Visit for Text {
            fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
                self.0 += &format!("{field}={value:?} ");
            }
        }
        let mut text = Text(String::new());
        event.record(&mut text);
        self.0.lock().unwrap().push(text.0);
    }
}

#[gpui::test]
fn the_log_says_what_happened_and_never_what_was_in_it(cx: &mut TestAppContext) {
    let (setup, cx) = open_with_a_terminal(cx);
    let secret = secret_of_newest_shell(&setup, cx);
    let tab = open_tabs_at(
        &setup,
        &["https://github.com/hidden-path?token=hidden-query"],
        cx,
    )[0];
    setup.web.set_title(tab, "hidden-title", cx);
    let kept = KeepsLogLines::default();
    let _keeping = tracing::subscriber::set_default(kept.clone());
    let refused = ask(
        &setup,
        run_script(&secret, tab, "return 'hidden-script'"),
        cx,
    );
    assert_eq!(refused.exit_code, 1);
    allow_full_access(&setup, &secret, tab, cx);
    setup
        .web
        .end_scripts_of_agents_with(tab, OutcomeOfScript::Returned(json!("hidden-result")));
    let answer = ask(
        &setup,
        run_script(&secret, tab, "return 'hidden-script'"),
        cx,
    );
    assert!(answer.text.contains("hidden-result"));
    ask(&setup, take_screenshot(&secret, tab), cx);
    let lines = kept.0.lock().unwrap().join("\n");
    for expected in [
        "page tools: terminal \"main\" asked for full page access for debugging on github.com, allowed for 15 minutes",
        "page tools: terminal \"main\" ran a script on github.com, 0 ms, worked",
        "page tools: terminal \"main\" took a picture on github.com, 0 ms, worked",
        "refused: the terminal has no full page access",
    ] {
        assert!(lines.contains(expected), "{expected:?} isn't in {lines}");
    }
    assert!(!lines.contains("hidden"), "{lines}");
}
