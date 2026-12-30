//! Full page access for debugging: an agent that builds a site mod asks you for one tab, and
//! for 15 minutes it may run any script in it and take pictures of it, on the site that it is
//! at. See plans/44-elements-and-screenshots-of-pages-for-agents-plan.md.
//!
//! The site is checked twice: here, against what the tab says now, and by the page itself, when
//! the script runs or the picture is taken. Nothing of the script, its result, the path or the
//! title gets to the log.

use super::{
    AnswerOfPageTools, CERTIFICATE_CAN_NOT_BE_TRUSTED, LONGEST_WAIT_FOR_THE_USER,
    NO_ANSWER_IN_TIME, NO_SUCH_TAB, PageToolsForTerminals, RESTART_TO_ASK_AGAIN, WhatPageToolsNeed,
    cut_address, describe_host, has_untrusted_certificate, wait_for_a_turn_to_ask,
    write_local_time_of_day,
};
use crate::{
    browser::{
        AnswerOfScript, BrowserEvent, ConsoleLine, Happened, OutcomeOfScript, PictureOfPage,
    },
    page_questions::{FullPageAccessChoice, FullPageAccessDialog},
    permissions::{HasFullPageAccess, Permissions, TerminalOfConfig},
    site_mods::ErrorOfSiteMod,
    tabs::{ShownInTab, Tab, TabId},
};
use futures::{FutureExt as _, select_biased};
use gpui::{AsyncApp, Context, Subscription, Task, WeakEntity};
use serde_json::{Value, json};
use std::{collections::HashMap, time::Duration};

/// In characters, as the agent gets it. Agents write a longer one to a file.
const LONGEST_ANSWER_OF_A_SCRIPT: usize = 50_000;
/// Of the tab's address in the dialog, in characters.
const LONGEST_ADDRESS_IN_THE_DIALOG: usize = 300;
/// Then the time that was left is surely over.
const A_LITTLE_LATER: Duration = Duration::from_millis(50);

pub const HAS_NO_FULL_PAGE_ACCESS: &str = "This terminal has no full page access to that tab. Ask with request_full_page_access_for_debugging.";
pub const FULL_PAGE_ACCESS_HAS_RUN_OUT: &str = "The 15 minutes of full page access that the user allowed have run out. Ask again with request_full_page_access_for_debugging.";
const FULL_PAGE_ACCESS_HAS_ENDED: &str = "The user ended the full page access to that tab.";
const THE_TAB_IS_NOT_LOADED: &str = "That tab isn't loaded. Ask the user to show it.";
const PAGE_KEPT_NO_CONSOLE_LINES: &str = "This page loaded before you had access, so its console lines and errors weren't kept. Reload it with location.reload(), and ask again when it has loaded.";

/// Tells the browser which tabs keep their console lines: only those with access now.
pub(super) struct KeepingOfConsoleLines {
    /// What the browser was told last: the sites of each tab.
    told: HashMap<TabId, Vec<String>>,
    /// Until the next access runs out.
    _until_the_next_one_ends: Option<Task<()>>,
    _following: [Subscription; 2],
}

impl KeepingOfConsoleLines {
    /// Also ends the access to a tab when it closes.
    pub fn start(needs: &WhatPageToolsNeed, cx: &mut Context<PageToolsForTerminals>) -> Self {
        let follow_permissions = cx.observe(&needs.permissions, |this, _, cx| {
            this.keep_console_lines_where_there_is_access(cx);
        });
        let follow_tabs = cx.subscribe(&needs.browser, |this, _, event: &BrowserEvent, cx| {
            if let Happened::TabClosed { tab, .. } = &event.what {
                let closed = tab.id;
                this.needs.permissions.update(cx, |permissions, cx| {
                    permissions.end_full_page_access_to_tab(closed, cx);
                });
            }
        });
        Self {
            told: HashMap::new(),
            _until_the_next_one_ends: None,
            _following: [follow_permissions, follow_tabs],
        }
    }
}

impl PageToolsForTerminals {
    fn keep_console_lines_where_there_is_access(&mut self, cx: &mut Context<Self>) {
        let allowed = self
            .needs
            .permissions
            .read(cx)
            .list_full_page_access_of_every_terminal(cx);
        let mut now: HashMap<TabId, Vec<String>> = HashMap::new();
        for access in &allowed {
            let sites = now.entry(access.tab).or_default();
            if !sites.contains(&access.site) {
                sites.push(access.site.clone());
            }
        }
        let keeping = &mut self.keeping_of_console_lines;
        let mut changed: Vec<(TabId, Vec<String>)> = keeping
            .told
            .keys()
            .filter(|tab| !now.contains_key(tab))
            .map(|tab| (*tab, Vec::new()))
            .collect();
        changed.extend(
            now.iter()
                .filter(|(tab, sites)| keeping.told.get(tab) != Some(sites))
                .map(|(tab, sites)| (*tab, sites.clone())),
        );
        keeping.told = now;
        let next_end = allowed.iter().map(|access| access.time_left).min();
        keeping._until_the_next_one_ends = next_end.map(|time_left| {
            cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(time_left + A_LITTLE_LATER)
                    .await;
                this.update(cx, |this, cx| {
                    this.keep_console_lines_where_there_is_access(cx)
                })
                .ok();
            })
        });
        self.needs.browser.update(cx, |browser, _| {
            for (tab, sites) in changed {
                browser.keep_console_lines_of_page(tab, sites);
            }
        });
    }
}

/// A tab that may be asked for, with its site and the dialog.
struct WantedFullPageAccess {
    tab: TabId,
    site: String,
    dialog: FullPageAccessDialog,
}

pub(super) async fn request_full_page_access(
    this: &WeakEntity<PageToolsForTerminals>,
    terminal: &TerminalOfConfig,
    tab: &str,
    cx: &mut AsyncApp,
) -> Option<AnswerOfPageTools> {
    // What can't be allowed is refused at once, without waiting.
    let wanted = this
        .update(cx, |this, cx| prepare_question(this, terminal, tab, cx))
        .ok()?;
    if let Err(answer) = wanted {
        return Some(answer);
    }
    let turn = match wait_for_a_turn_to_ask(this, cx).await? {
        Ok(turn) => turn,
        Err(answer) => return Some(answer),
    };
    // The tab may be elsewhere now.
    let wanted = this
        .update(cx, |this, cx| prepare_question(this, terminal, tab, cx))
        .ok()?;
    let WantedFullPageAccess {
        tab: id,
        site,
        dialog,
    } = match wanted {
        Ok(wanted) => wanted,
        Err(answer) => return Some(answer),
    };
    let (ask, window) = this
        .read_with(cx, |this, _| {
            (
                this.needs.ask_about_full_page_access.clone(),
                this.needs.window,
            )
        })
        .ok()?;
    let open = window.update(cx, |_, window, _| ask(dialog, window)).ok()?;
    let mut choice = open.choice.fuse();
    let mut too_late = cx
        .background_executor()
        .timer(LONGEST_WAIT_FOR_THE_USER)
        .fuse();
    let choice = select_biased! {
        choice = choice => Some(choice.unwrap_or(FullPageAccessChoice::DontAllow)),
        _ = too_late => None,
    };
    let log = |how: &str| {
        tracing::info!(
            "page tools: terminal \"{}\" asked for full page access for debugging on {}, {how}",
            terminal.terminal_id,
            describe_host(&site)
        );
    };
    let answer = match choice {
        None => {
            (open.close)();
            log("no answer in time");
            AnswerOfPageTools::failed(NO_ANSWER_IN_TIME)
        }
        Some(FullPageAccessChoice::DontAllow) => {
            log("refused");
            AnswerOfPageTools::worked(format!(
                "refused: the user didn't allow full page access to {site}."
            ))
        }
        Some(FullPageAccessChoice::AllowFor15Minutes) => {
            // The user allowed the site that the dialog named, and no other.
            let allowed = this
                .update(cx, |this, cx| {
                    let (_, site_now, _) = find_tab_that_can_be_asked_for(this, tab, cx)?;
                    if site_now != site {
                        return Err(AnswerOfPageTools::failed(
                            "The tab went to another site while the user was asked, so nothing was allowed. Ask again.",
                        ));
                    }
                    Ok(this.needs.permissions.update(cx, |permissions, cx| {
                        permissions.allow_full_page_access_for_debugging(terminal, id, &site, cx)
                    }))
                })
                .ok()?;
            match allowed {
                Ok(until) => {
                    log("allowed for 15 minutes");
                    AnswerOfPageTools::worked(format!(
                        "allowed for 15 minutes, until {}, while this tab is on {site}. To also hear its console lines and errors, reload it first with location.reload() in run_script_in_page.",
                        write_local_time_of_day(until)
                    ))
                }
                Err(answer) => {
                    log("allowed, but the tab had changed");
                    answer
                }
            }
        }
    };
    drop(turn);
    Some(answer)
}

/// Or the answer at once, without a dialog.
fn prepare_question(
    this: &mut PageToolsForTerminals,
    terminal: &TerminalOfConfig,
    tab: &str,
    cx: &mut Context<PageToolsForTerminals>,
) -> Result<WantedFullPageAccess, AnswerOfPageTools> {
    if this.is_dont_ask_again_on {
        return Err(AnswerOfPageTools::failed(RESTART_TO_ASK_AGAIN));
    }
    let (tab, site, address) = find_tab_that_can_be_asked_for(this, tab, cx)?;
    let permissions = this.needs.permissions.read(cx);
    if let HasFullPageAccess::Until(until) =
        permissions.find_full_page_access(terminal, tab, &address, cx)
    {
        return Err(AnswerOfPageTools::worked(format!(
            "already allowed, until {}, while this tab is on {site}.",
            write_local_time_of_day(until)
        )));
    }
    let dialog = FullPageAccessDialog {
        terminal_id: terminal.terminal_id.clone(),
        host: describe_host(&site),
        address: describe_address_for_the_dialog(&address),
    };
    Ok(WantedFullPageAccess { tab, site, dialog })
}

/// The tab, its site and its address, if a terminal may be given full access to it.
fn find_tab_that_can_be_asked_for(
    this: &PageToolsForTerminals,
    tab: &str,
    cx: &mut Context<PageToolsForTerminals>,
) -> Result<(TabId, String, String), AnswerOfPageTools> {
    let tab = find_tab_as_it_is_now(this, tab, cx)?;
    if has_untrusted_certificate(&tab) {
        return Err(AnswerOfPageTools::failed(CERTIFICATE_CAN_NOT_BE_TRUSTED));
    }
    let site = Permissions::find_site_for_full_page_access(&tab.url).map_err(|why| {
        AnswerOfPageTools::failed(format!("Full access to that tab can't be allowed: {why}."))
    })?;
    Ok((tab.id, site, tab.url))
}

fn find_tab_as_it_is_now(
    this: &PageToolsForTerminals,
    tab: &str,
    cx: &mut Context<PageToolsForTerminals>,
) -> Result<Tab, AnswerOfPageTools> {
    let id = TabId::from_text(tab).ok_or_else(|| AnswerOfPageTools::failed(NO_SUCH_TAB))?;
    let tab = this.needs.browser.update(cx, |browser, cx| {
        browser.bring_tab_up_to_date(id, cx);
        browser.read_tab_store().tab(id).cloned()
    });
    tab.ok_or_else(|| AnswerOfPageTools::failed(NO_SUCH_TAB))
}

/// Without `?…`, `#…`, and a name and password, and cut.
fn describe_address_for_the_dialog(address: &str) -> String {
    let mut url = match url::Url::parse(address) {
        Ok(url) => url,
        Err(_) => return String::new(),
    };
    url.set_username("").ok();
    url.set_password(None).ok();
    let address = cut_address(url.as_str());
    let mut short: String = address
        .chars()
        .take(LONGEST_ADDRESS_IN_THE_DIALOG)
        .collect();
    if short.len() < address.len() {
        short.push('…');
    }
    short
}

/// A tab that the terminal has full access to, where it is now.
struct TabWithFullPageAccess {
    id: TabId,
    /// As the page must say it too.
    site: String,
    address: String,
}

/// Or why not. `what` was asked for, such as "ran a script".
fn find_tab_with_full_page_access(
    this: &PageToolsForTerminals,
    terminal: &TerminalOfConfig,
    tab: &str,
    what: &str,
    cx: &mut Context<PageToolsForTerminals>,
) -> Result<TabWithFullPageAccess, AnswerOfPageTools> {
    let tab = find_tab_as_it_is_now(this, tab, cx)?;
    let access = this
        .needs
        .permissions
        .read(cx)
        .find_full_page_access(terminal, tab.id, &tab.url, cx);
    match access {
        HasFullPageAccess::Until(_) => {}
        HasFullPageAccess::OnlyWhenTheTabIsBackAt { site } => {
            log_use(
                terminal,
                what,
                &tab.url,
                "refused: the tab is on another site",
            );
            return Err(AnswerOfPageTools::failed(format!(
                "The tab went to another site. Full page access works again when it is back on {site}."
            )));
        }
        HasFullPageAccess::NoMoreBecauseTheTimeRanOut => {
            log_use(terminal, what, &tab.url, "refused: the time has run out");
            return Err(AnswerOfPageTools::failed(FULL_PAGE_ACCESS_HAS_RUN_OUT));
        }
        HasFullPageAccess::No => {
            log_use(
                terminal,
                what,
                &tab.url,
                "refused: the terminal has no full page access",
            );
            return Err(AnswerOfPageTools::failed(HAS_NO_FULL_PAGE_ACCESS));
        }
    }
    // Also if it had one when it was allowed.
    if has_untrusted_certificate(&tab) {
        log_use(
            terminal,
            what,
            &tab.url,
            "refused: its certificate can't be trusted",
        );
        return Err(AnswerOfPageTools::failed(CERTIFICATE_CAN_NOT_BE_TRUSTED));
    }
    let browser = this.needs.browser.read(cx);
    if tab.shows() != ShownInTab::WebPage || !browser.has_live_page(tab.id) {
        return Err(AnswerOfPageTools::failed(THE_TAB_IS_NOT_LOADED));
    }
    let site = Permissions::find_site_for_full_page_access(&tab.url)
        .map_err(|why| AnswerOfPageTools::failed(format!("That tab can't be used: {why}.")))?;
    Ok(TabWithFullPageAccess {
        id: tab.id,
        site,
        address: tab.url,
    })
}

/// The user may have ended it while the page was busy. Then the agent gets nothing more.
fn still_has_full_page_access(
    this: &WeakEntity<PageToolsForTerminals>,
    terminal: &TerminalOfConfig,
    tab: &TabWithFullPageAccess,
    cx: &AsyncApp,
) -> Option<bool> {
    this.read_with(cx, |this, cx| {
        let permissions = this.needs.permissions.read(cx);
        let access = permissions.find_full_page_access(terminal, tab.id, &tab.site, cx);
        // One that ran out meanwhile was there when the script started.
        matches!(
            access,
            HasFullPageAccess::Until(_) | HasFullPageAccess::NoMoreBecauseTheTimeRanOut
        )
    })
    .ok()
}

const RAN_A_SCRIPT: &str = "ran a script";
const TOOK_A_PICTURE: &str = "took a picture";

pub(super) async fn run_script_in_page(
    this: &WeakEntity<PageToolsForTerminals>,
    terminal: &TerminalOfConfig,
    tab: &str,
    script: &str,
    cx: &mut AsyncApp,
) -> Option<AnswerOfPageTools> {
    let started = cx.background_executor().now();
    let asked = this
        .update(cx, |this, cx| {
            let tab = find_tab_with_full_page_access(this, terminal, tab, RAN_A_SCRIPT, cx)?;
            let ran = this.needs.browser.update(cx, |browser, cx| {
                browser.run_script_in_page(tab.id, &tab.site, script, cx)
            });
            Ok((tab, ran))
        })
        .ok()?;
    let (tab, ran) = match asked {
        Ok(asked) => asked,
        Err(answer) => return Some(answer),
    };
    let ran = ran.await.unwrap_or_else(|_| Err("the tab closed".into()));
    let took = cx.background_executor().now() - started;
    let how = match &ran {
        Ok(AnswerOfScript {
            outcome: OutcomeOfScript::Returned(_),
            ..
        }) => "worked",
        Ok(AnswerOfScript {
            outcome: OutcomeOfScript::TookTooLong,
            ..
        }) => "took too long",
        _ => "failed",
    };
    log_use(
        terminal,
        RAN_A_SCRIPT,
        &tab.site,
        &format!("{} ms, {how}", took.as_millis()),
    );
    if !still_has_full_page_access(this, terminal, &tab, cx)? {
        return Some(AnswerOfPageTools::failed(FULL_PAGE_ACCESS_HAS_ENDED));
    }
    let answer = match ran {
        Ok(answer) => answer,
        Err(problem) => return Some(AnswerOfPageTools::failed(problem)),
    };
    let errors = this
        .read_with(cx, |this, cx| {
            (this.needs.list_errors_of_site_mods)(&tab.address, cx)
        })
        .ok()?;
    Some(AnswerOfPageTools::worked(write_answer_of_script(
        answer, errors,
    )))
}

/// JSON of at most [`LONGEST_ANSWER_OF_A_SCRIPT`] characters. What doesn't fit is left out, the
/// oldest first, and it says so: lines of the console, then errors of site mods, and then the
/// result.
fn write_answer_of_script(answer: AnswerOfScript, errors: Vec<ErrorOfSiteMod>) -> String {
    let AnswerOfScript {
        outcome,
        address,
        console_lines_and_errors,
    } = answer;
    let mut described = json!({ "address": address });
    let too_much = json!({ "message": format!(
        "The script returned more than {LONGEST_ANSWER_OF_A_SCRIPT} characters. Return less."
    ) });
    match outcome {
        OutcomeOfScript::Returned(result) => described["result"] = result,
        OutcomeOfScript::Threw { message, stack } => {
            described["error"] = json!({ "message": message, "stack": stack });
        }
        OutcomeOfScript::ReturnedTooMuch => described["error"] = too_much.clone(),
        OutcomeOfScript::TookTooLong => {
            described["error"] = json!({ "message": "The script took longer than 10 seconds." });
        }
    }
    if console_lines_and_errors.is_none() {
        described["aboutConsoleLines"] = PAGE_KEPT_NO_CONSOLE_LINES.into();
    }
    let mut lines: Vec<ConsoleLine> = console_lines_and_errors.unwrap_or_default();
    let mut errors: Vec<Value> = errors
        .into_iter()
        .map(|error| json!({ "mod": error.mod_id, "message": error.message }))
        .collect();
    let mut left_out = 0;
    loop {
        described["consoleLinesAndErrorsOfPage"] = serde_json::to_value(&lines).unwrap_or_default();
        described["errorsOfSiteMods"] = errors.clone().into();
        if left_out > 0 {
            described["leftOut"] = format!(
                "{left_out} older lines and errors, because the answer was too long. Return less."
            )
            .into();
        }
        let text = described.to_string();
        if text.chars().count() <= LONGEST_ANSWER_OF_A_SCRIPT {
            return text;
        }
        // Half of them each time, so that this ends soon.
        let from = match (lines.is_empty(), errors.is_empty()) {
            (false, _) => {
                let half = lines.len().div_ceil(2);
                lines.drain(..half);
                half
            }
            (true, false) => {
                let half = errors.len().div_ceil(2);
                errors.drain(..half);
                half
            }
            (true, true) if described.get("result").is_some() => {
                described
                    .as_object_mut()
                    .expect("it is an object")
                    .remove("result");
                described["error"] = too_much.clone();
                0
            }
            // Only the address is left, which a page can make as long as it likes.
            (true, true) => {
                described["address"] = cut_address(&address)
                    .chars()
                    .take(1_000)
                    .collect::<String>()
                    .into();
                0
            }
        };
        left_out += from;
    }
}

pub(super) async fn take_screenshot_of_page(
    this: &WeakEntity<PageToolsForTerminals>,
    terminal: &TerminalOfConfig,
    tab: &str,
    cx: &mut AsyncApp,
) -> Option<AnswerOfPageTools> {
    let started = cx.background_executor().now();
    let asked = this
        .update(cx, |this, cx| {
            let tab = find_tab_with_full_page_access(this, terminal, tab, TOOK_A_PICTURE, cx)?;
            let taken = this.needs.browser.update(cx, |browser, cx| {
                browser.take_picture_of_page(tab.id, &tab.site, cx)
            });
            Ok((tab, taken))
        })
        .ok()?;
    let (tab, taken) = match asked {
        Ok(asked) => asked,
        Err(answer) => return Some(answer),
    };
    let taken = taken.await.unwrap_or_else(|_| Err("the tab closed".into()));
    let took = cx.background_executor().now() - started;
    let how = match &taken {
        Ok(_) => "worked",
        Err(_) => "failed",
    };
    log_use(
        terminal,
        TOOK_A_PICTURE,
        &tab.site,
        &format!("{} ms, {how}", took.as_millis()),
    );
    if !still_has_full_page_access(this, terminal, &tab, cx)? {
        return Some(AnswerOfPageTools::failed(FULL_PAGE_ACCESS_HAS_ENDED));
    }
    Some(match taken {
        Ok(picture) => AnswerOfPageTools {
            text: describe_picture(&picture),
            is_error: false,
            picture: picture.png,
        },
        Err(problem) => AnswerOfPageTools::failed(problem),
    })
}

/// One line.
fn describe_picture(picture: &PictureOfPage) -> String {
    let part = &picture.shown_part;
    format!(
        "{} x {} pixels: the {:.0} x {:.0} CSS pixels that the tab shows now, scrolled to {:.0}, {:.0} of a page of {:.0} x {:.0}.",
        picture.width,
        picture.height,
        part.width,
        part.height,
        part.scrolled_to_x,
        part.scrolled_to_y,
        part.width_of_page,
        part.height_of_page
    )
}

/// `what` is such as "ran a script". Only the host, and never the script or what it gave back.
fn log_use(terminal: &TerminalOfConfig, what: &str, address: &str, how: &str) {
    let what = match how.starts_with("refused") {
        true => format!("asked for what needs full page access ({what})"),
        false => what.to_string(),
    };
    tracing::info!(
        "page tools: terminal \"{}\" {what} on {}, {how}",
        terminal.terminal_id,
        describe_host(address)
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dialog_gets_an_address_that_can_not_hold_secrets_or_fill_it() {
        let describe = describe_address_for_the_dialog;
        assert_eq!(
            describe("https://github.com/a?code=1#x"),
            "https://github.com/a"
        );
        assert_eq!(
            describe("https://github.com:x@evil.example/a"),
            "https://evil.example/a"
        );
        assert_eq!(
            describe("https://a.example/caf\u{e9} \u{202e}"),
            "https://a.example/caf%C3%A9%20%E2%80%AE"
        );
        let long = describe(&format!("https://a.example/{}", "x".repeat(1_000)));
        assert_eq!(long.chars().count(), 301);
        assert!(long.ends_with("x…"));
    }

    fn answer(outcome: OutcomeOfScript, lines: usize) -> AnswerOfScript {
        let line = |number| ConsoleLine {
            time: "t".into(),
            kind: "log".into(),
            text: format!("line {number} {}", "x".repeat(1_900)),
        };
        AnswerOfScript {
            outcome,
            address: "https://a.example/".into(),
            console_lines_and_errors: Some((0..lines).map(line).collect()),
        }
    }

    fn write(answer: AnswerOfScript, errors: usize) -> Value {
        let error = ErrorOfSiteMod {
            mod_id: "m".into(),
            message: "é".repeat(2_000),
        };
        let text = write_answer_of_script(answer, vec![error; errors]);
        assert!(text.chars().count() <= LONGEST_ANSWER_OF_A_SCRIPT);
        serde_json::from_str(&text).unwrap()
    }

    #[test]
    fn an_answer_that_is_too_long_loses_its_oldest_lines_first_and_says_so() {
        let short = write(answer(OutcomeOfScript::Returned(json!([1])), 2), 1);
        assert_eq!(short["result"], json!([1]));
        assert_eq!(
            short["consoleLinesAndErrorsOfPage"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
        assert_eq!(short["errorsOfSiteMods"][0]["mod"], "m");
        assert!(short.get("leftOut").is_none() && short.get("error").is_none());

        let many = write(
            answer(OutcomeOfScript::Returned(json!("r".repeat(20_000))), 200),
            3,
        );
        assert_eq!(many["result"].as_str().unwrap().len(), 20_000);
        let lines = many["consoleLinesAndErrorsOfPage"].as_array().unwrap();
        assert!(
            lines.last().unwrap()["text"]
                .as_str()
                .unwrap()
                .starts_with("line 199 ")
        );
        assert!(many["leftOut"].as_str().unwrap().contains("older lines"));
        assert_eq!(many["errorsOfSiteMods"].as_array().unwrap().len(), 3);

        let much = write(
            answer(OutcomeOfScript::Returned(json!("r".repeat(49_995))), 0),
            0,
        );
        assert!(much.get("result").is_none());
        assert!(
            much["error"]["message"]
                .as_str()
                .unwrap()
                .contains("Return less")
        );
        let mut endless = answer(OutcomeOfScript::Returned(json!(1)), 0);
        endless.address = format!("https://a.example/{}", "x".repeat(60_000));
        assert_eq!(
            write(endless, 0)["error"]["message"],
            much["error"]["message"]
        );
    }
}
