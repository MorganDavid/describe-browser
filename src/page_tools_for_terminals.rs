//! What an agent in a Describe terminal may do with pages: see the tabs you looked at last, ask
//! you for a site, and list and call the tools of pages that you allowed for that terminal.
//! Every request comes with the secret of the terminal's shell, so only programs in that
//! terminal can ask. See plans/40-page-tools-over-mcp-plan.md.
//!
//! Goes in: requests, each with a secret. Whether terminals are allowed, whether a terminal may
//! use an address and whether a pattern may be allowed, from the permissions box. Which
//! terminal has a secret, from the terminals box. Tabs, their tools and calls, from the
//! browser. A way to ask you. Comes out: answers for the agent, what you chose (to the
//! permissions box), and log lines. Hidden: the order of the checks, the limits, one question
//! at a time for each terminal, Don't Ask Again, and what the answers say. It knows no WebKit,
//! no socket, no file and no pattern syntax.

use crate::{
    browser::{Browser, ToolOfPage, is_allowed_name_of_tool},
    page_questions::{AskAboutConnection, ConnectionChoice, ConnectionDialog},
    permissions::{HowLong, MayTerminalUseAddress, Permissions, TerminalOfConfig},
    site_patterns::SitePattern,
    tabs::{ShownInTab, TabId},
    terminals::Terminals,
};
use futures::{FutureExt as _, future::join_all, select_biased};
use gpui::{AnyWindowHandle, App, AppContext as _, AsyncApp, Context, Entity, Task, WeakEntity};
use serde_json::{Value, json};
use futures::channel::oneshot;
use std::{
    collections::VecDeque,
    time::{Duration, SystemTime},
};

/// How long a question waits for you. Then the dialog closes, and nothing is allowed.
pub const LONGEST_WAIT_FOR_THE_USER: Duration = Duration::from_secs(60);
/// How long a question waits behind the questions of other agents, before its own 60 seconds.
pub const LONGEST_WAIT_BEHIND_OTHER_QUESTIONS: Duration = Duration::from_secs(4 * 60);
/// The tabs you looked at most recently, which the agent sees also if it may not use them.
const RECENT_TABS: usize = 5;

pub const NOT_IN_A_TERMINAL: &str = "This isn't a terminal in Describe. Page tools only work there.";
pub const TERMINALS_ARE_OFF: &str =
    "Terminals are off in Describe. Only the user can turn them on: Describe → Allow Terminals.";
pub const SHELL_HAS_ENDED: &str = "This terminal's shell has ended or was restarted. Start the agent again in the terminal.";
pub const MAY_NOT_USE_THE_TAB: &str =
    "This terminal may not use that tab. Ask with request_connection.";
pub const CERTIFICATE_CAN_NOT_BE_TRUSTED: &str =
    "That tab's certificate can't be trusted, so it may not be the website it says. Its tools can't be used.";
pub const TIME_RAN_OUT: &str = "The 5 minutes the user allowed for this site have run out. Ask again with request_connection.";
pub const NO_SUCH_TAB: &str = "There is no tab with that ID.";
pub const RESTART_TO_ASK_AGAIN: &str = "The user chose Don't Ask Again for connection requests. Tell them: to let me ask for access to a site again, restart Describe.";
pub const NO_ANSWER_IN_TIME: &str = "The user did not respond within 60 seconds.";
pub const WAITED_TOO_LONG_FOR_THE_USER: &str = "The user was answering other questions about sites, and didn't get to this one in time. Ask again later.";

/// What an agent asks, with the secret of its terminal's shell.
#[derive(Clone, Debug, PartialEq)]
pub enum PageToolRequest {
    ListTabs {
        secret: String,
    },
    RequestConnection {
        secret: String,
        wanted: WantedConnection,
    },
    CallPageTool {
        secret: String,
        tab: String,
        tool: String,
        /// A JSON object, as text.
        arguments: String,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum WantedConnection {
    /// Exactly the address of this tab, by its ID.
    Tab(String),
    Pattern(String),
}

/// Text for the agent. An error, if `is_error`.
#[derive(Clone, Debug, PartialEq)]
pub struct AnswerOfPageTools {
    pub text: String,
    pub is_error: bool,
}

impl AnswerOfPageTools {
    fn worked(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            is_error: false,
        }
    }

    fn failed(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            is_error: true,
        }
    }
}

/// What the box needs, given once.
pub struct WhatPageToolsNeed {
    pub permissions: Entity<Permissions>,
    pub terminals: Entity<Terminals>,
    pub browser: Entity<Browser>,
    /// The name of the config in use, which stays the same until a restart.
    pub config: String,
    pub ask_about_connection: AskAboutConnection,
    /// Where dialogs are shown.
    pub window: AnyWindowHandle,
}

pub struct PageToolsForTerminals {
    needs: WhatPageToolsNeed,
    /// For the whole browser, until it starts again. Nothing else turns it off.
    is_dont_ask_again_on: bool,
    /// How to close the question that is on screen. Only one at a time: macOS would queue a
    /// second sheet out of sight, where it can't be closed and its 60 seconds would run.
    open_question: Option<Box<dyn FnOnce()>>,
    /// Whether a question has the dialog now, or is about to show it.
    is_dialog_taken: bool,
    /// The questions that wait for the dialog, oldest first. Each is told when it is its turn.
    waiting_for_the_dialog: VecDeque<oneshot::Sender<()>>,
}

impl PageToolsForTerminals {
    pub fn new(needs: WhatPageToolsNeed, cx: &mut App) -> Entity<Self> {
        cx.new(|_| Self {
            needs,
            is_dont_ask_again_on: false,
            open_question: None,
            is_dialog_taken: false,
            waiting_for_the_dialog: VecDeque::new(),
        })
    }

    /// `None` if the dialog is free: then it is this question's now. Otherwise a receiver that
    /// hears when it is, or is canceled if the user chose Don't Ask Again meanwhile.
    fn take_the_dialog_or_wait(&mut self) -> Option<oneshot::Receiver<()>> {
        if !self.is_dialog_taken {
            self.is_dialog_taken = true;
            return None;
        }
        let (turn, receiver) = oneshot::channel();
        self.waiting_for_the_dialog.push_back(turn);
        Some(receiver)
    }

    /// To the oldest question that still waits. One that gave up has dropped its receiver.
    fn pass_the_dialog_on(&mut self) {
        while let Some(next) = self.waiting_for_the_dialog.pop_front() {
            if next.send(()).is_ok() {
                return;
            }
        }
        self.is_dialog_taken = false;
    }

    /// Each request is answered by itself, so an open dialog or a slow tool holds up nothing.
    pub fn answer(this: &Entity<Self>, request: PageToolRequest, cx: &mut App) -> Task<AnswerOfPageTools> {
        let this = this.downgrade();
        cx.spawn(async move |cx| {
            answer_request(&this, request, cx)
                .await
                .unwrap_or_else(|| AnswerOfPageTools::failed("Describe is closing."))
        })
    }

    /// Which terminal asks, or why it can't.
    fn find_terminal(&self, secret: &str, cx: &App) -> Result<TerminalOfConfig, AnswerOfPageTools> {
        if secret.is_empty() {
            return Err(AnswerOfPageTools::failed(NOT_IN_A_TERMINAL));
        }
        if !self.needs.permissions.read(cx).allows_terminals() {
            return Err(AnswerOfPageTools::failed(TERMINALS_ARE_OFF));
        }
        let terminals = self.needs.terminals.read(cx);
        match terminals.find_terminal_with_secret(secret, cx) {
            Some(terminal_id) => Ok(TerminalOfConfig {
                config: self.needs.config.clone(),
                terminal_id,
            }),
            None => Err(AnswerOfPageTools::failed(SHELL_HAS_ENDED)),
        }
    }
}

/// `None` if the browser has gone.
async fn answer_request(
    this: &WeakEntity<PageToolsForTerminals>,
    request: PageToolRequest,
    cx: &mut AsyncApp,
) -> Option<AnswerOfPageTools> {
    let secret = match &request {
        PageToolRequest::ListTabs { secret }
        | PageToolRequest::RequestConnection { secret, .. }
        | PageToolRequest::CallPageTool { secret, .. } => secret.clone(),
    };
    let terminal = this
        .read_with(cx, |this, cx| this.find_terminal(&secret, cx))
        .ok()?;
    let terminal = match terminal {
        Ok(terminal) => terminal,
        Err(why) => return Some(why),
    };
    match request {
        PageToolRequest::ListTabs { .. } => list_tabs(this, &terminal, cx).await,
        PageToolRequest::RequestConnection { wanted, .. } => {
            request_connection(this, &terminal, wanted, cx).await
        }
        PageToolRequest::CallPageTool {
            tab,
            tool,
            arguments,
            ..
        } => call_page_tool(this, &terminal, &tab, &tool, &arguments, cx).await,
    }
}

/// One tab, as the agent sees it.
struct ListedTab {
    id: TabId,
    url: String,
    title: String,
    is_on_screen: bool,
    is_loaded: bool,
    may_use: bool,
}

/// The tabs shown most recently, and every tab this terminal may use, newest first, each once.
async fn list_tabs(
    this: &WeakEntity<PageToolsForTerminals>,
    terminal: &TerminalOfConfig,
    cx: &mut AsyncApp,
) -> Option<AnswerOfPageTools> {
    let (listed, asked) = this
        .update(cx, |this, cx| {
            let permissions = this.needs.permissions.read(cx);
            let browser = this.needs.browser.read(cx);
            let shown = browser.read_tab_store().shown();
            let tabs = browser.list_tabs_shown_most_recently_first();
            let mut listed = Vec::new();
            for (place, tab) in tabs.into_iter().enumerate() {
                let may = permissions.terminal_may_use_address(terminal, &tab.url, cx);
                let may_use = may == MayTerminalUseAddress::Yes && !has_untrusted_certificate(tab);
                if place >= RECENT_TABS && !may_use {
                    continue;
                }
                let is_page = tab.shows() == ShownInTab::WebPage;
                listed.push(ListedTab {
                    id: tab.id,
                    url: match may_use {
                        true => tab.url.clone(),
                        false => cut_address(&tab.url),
                    },
                    title: tab.title.clone(),
                    is_on_screen: Some(tab.id) == shown,
                    is_loaded: is_page && browser.has_live_page(tab.id),
                    may_use,
                });
            }
            let browser = this.needs.browser.clone();
            let asked: Vec<_> = listed
                .iter()
                .filter(|tab| tab.may_use && tab.is_loaded)
                .map(|tab| {
                    let id = tab.id;
                    // Not cut: only tabs it may use are asked.
                    let checked_address = tab.url.clone();
                    let asked = browser.update(cx, |browser, cx| {
                        browser.ask_for_tools_of_page(id, &checked_address, cx)
                    });
                    (id, asked)
                })
                .collect();
            (listed, asked)
        })
        .ok()?;
    let ids: Vec<TabId> = asked.iter().map(|(id, _)| *id).collect();
    let answers = join_all(asked.into_iter().map(|(_, asked)| asked)).await;
    let mut tools_of: std::collections::HashMap<TabId, Result<Vec<ToolOfPage>, String>> = std::collections::HashMap::new();
    for (id, answer) in ids.into_iter().zip(answers) {
        tools_of.insert(id, answer.unwrap_or_else(|_| Err("the tab closed".into())));
    }
    // A tab that went elsewhere meanwhile keeps its tools to itself.
    let still_may_use = this
        .read_with(cx, |this, cx| {
            let permissions = this.needs.permissions.read(cx);
            let store = this.needs.browser.read(cx).read_tab_store();
            let ids = tools_of.keys().copied();
            let still = ids.filter(|id| {
                let tab = store.tab(*id);
                tab.is_some_and(|tab| {
                    permissions.terminal_may_use_address(terminal, &tab.url, cx)
                        == MayTerminalUseAddress::Yes
                        && !has_untrusted_certificate(tab)
                })
            });
            still.collect::<Vec<_>>()
        })
        .ok()?;
    let mut count_of_tools = 0;
    let tabs: Vec<Value> = listed
        .iter()
        .map(|tab| {
            let mut described = json!({
                "id": tab.id.uuid().to_string(),
                "url": tab.url,
                "title": tab.title,
                "isOnScreen": tab.is_on_screen,
                "isLoaded": tab.is_loaded,
                "mayUse": tab.may_use,
            });
            match tools_of.get(&tab.id) {
                Some(_) if !still_may_use.contains(&tab.id) => {
                    described["toolsProblem"] = "the tab went to another address".into();
                }
                Some(Ok(tools)) => {
                    count_of_tools += tools.len();
                    described["tools"] = serde_json::to_value(tools).unwrap_or_default();
                }
                Some(Err(problem)) => described["toolsProblem"] = problem.clone().into(),
                None => {}
            }
            described
        })
        .collect();
    tracing::info!(
        "page tools: terminal \"{}\" listed {} tabs with {count_of_tools} tools",
        terminal.terminal_id,
        tabs.len()
    );
    let text = serde_json::to_string_pretty(&json!({ "tabs": tabs })).unwrap_or_default();
    Some(AnswerOfPageTools::worked(text))
}

async fn request_connection(
    this: &WeakEntity<PageToolsForTerminals>,
    terminal: &TerminalOfConfig,
    wanted: WantedConnection,
    cx: &mut AsyncApp,
) -> Option<AnswerOfPageTools> {
    // A pattern that can't be allowed is refused at once, without waiting.
    let asked = this
        .update(cx, |this, cx| prepare_question(this, terminal, wanted.clone(), cx))
        .ok()?;
    if let Err(answer) = asked {
        return Some(answer);
    }
    let turn = this.update(cx, |this, _| this.take_the_dialog_or_wait()).ok()?;
    if let Some(turn) = turn {
        let mut turn = turn.fuse();
        let mut too_late = cx
            .background_executor()
            .timer(LONGEST_WAIT_BEHIND_OTHER_QUESTIONS)
            .fuse();
        let has_the_dialog = select_biased! {
            turn = turn => turn.is_ok(),
            _ = too_late => return Some(AnswerOfPageTools::failed(WAITED_TOO_LONG_FOR_THE_USER)),
        };
        if !has_the_dialog {
            return Some(AnswerOfPageTools::failed(RESTART_TO_ASK_AGAIN));
        }
    }
    // Much may have changed while it waited, such as the user allowing the site.
    let asked = this
        .update(cx, |this, cx| {
            let asked = prepare_question(this, terminal, wanted, cx);
            if asked.is_err() {
                this.pass_the_dialog_on();
            }
            asked
        })
        .ok()?;
    let (pattern, shown_pattern, dialog) = match asked {
        Ok(asked) => asked,
        Err(answer) => return Some(answer),
    };
    let ask = this
        .read_with(cx, |this, _| (this.needs.ask_about_connection.clone(), this.needs.window))
        .ok()?;
    let (ask_about_connection, window) = ask;
    let Ok(open) = window.update(cx, |_, window, _| ask_about_connection(dialog, window)) else {
        this.update(cx, |this, _| this.pass_the_dialog_on()).ok();
        return None;
    };
    let mut choice = open.choice.fuse();
    let close = open.close;
    this.update(cx, |this, _| {
        this.open_question = Some(close);
    })
    .ok()?;
    let mut too_late = cx
        .background_executor()
        .timer(LONGEST_WAIT_FOR_THE_USER)
        .fuse();
    let choice = select_biased! {
        choice = choice => Some(choice.unwrap_or(ConnectionChoice::DontAllow)),
        _ = too_late => None,
    };
    let host = describe_host(&shown_pattern);
    let answer = this
        .update(cx, |this, cx| {
            let close = this.open_question.take();
            let log = |what: &str| {
                tracing::info!(
                    "page tools: terminal \"{}\" asked for {host}, {what}",
                    terminal.terminal_id
                );
            };
            let Some(choice) = choice else {
                if let Some(close) = close {
                    close();
                }
                log("no answer in time");
                return AnswerOfPageTools::failed(NO_ANSWER_IN_TIME);
            };
            let how_long = match choice {
                ConnectionChoice::AlwaysAllow => HowLong::Always,
                ConnectionChoice::AllowForAWhile => HowLong::ForAWhile,
                ConnectionChoice::DontAllow => {
                    log("refused");
                    return AnswerOfPageTools::worked(format!(
                        "refused: the user didn't allow {shown_pattern}."
                    ));
                }
                ConnectionChoice::DontAskAgain => {
                    this.is_dont_ask_again_on = true;
                    // Every question that waits hears it at once.
                    this.waiting_for_the_dialog.clear();
                    tracing::info!(
                        "page tools: the user chose Don't Ask Again, so no terminal can ask until the browser restarts"
                    );
                    return AnswerOfPageTools::failed(RESTART_TO_ASK_AGAIN);
                }
            };
            let allowed = this.needs.permissions.update(cx, |permissions, cx| {
                permissions.allow_site_for_terminal(terminal, &pattern, how_long, cx)
            });
            if let Some(why) = &allowed.problem_writing_it {
                tracing::warn!("{why}");
            }
            match allowed.until {
                None => {
                    log("always allowed");
                    AnswerOfPageTools::worked(format!("always allowed: {shown_pattern}"))
                }
                Some(until) => {
                    log("allowed for 5 minutes");
                    AnswerOfPageTools::worked(format!(
                        "allowed for 5 minutes, until {}: {shown_pattern}",
                        write_local_time_of_day(until)
                    ))
                }
            }
        })
        .ok()?;
    this.update(cx, |this, _| this.pass_the_dialog_on()).ok();
    Some(answer)
}

/// The pattern, how the agent may see it, and the dialog. Or the answer at once, without one.
fn prepare_question(
    this: &mut PageToolsForTerminals,
    terminal: &TerminalOfConfig,
    wanted: WantedConnection,
    cx: &mut Context<PageToolsForTerminals>,
) -> Result<(SitePattern, String, ConnectionDialog), AnswerOfPageTools> {
    if this.is_dont_ask_again_on {
        return Err(AnswerOfPageTools::failed(RESTART_TO_ASK_AGAIN));
    }
    let browser = this.needs.browser.read(cx);
    let (pattern, shown_pattern) = match wanted {
        WantedConnection::Tab(id) => {
            let tab = TabId::from_text(&id).and_then(|id| browser.read_tab_store().tab(id));
            let Some(tab) = tab else {
                return Err(AnswerOfPageTools::failed(NO_SUCH_TAB));
            };
            let pattern = SitePattern::for_exact_address(&tab.url)
                .map(|pattern| pattern.write())
                .and_then(|pattern| Permissions::check_pattern_for_terminal(&pattern));
            match pattern {
                Ok(pattern) => {
                    let shown = cut_address(&pattern.write());
                    (pattern, shown)
                }
                Err(why) => {
                    return Err(AnswerOfPageTools::failed(format!(
                        "That tab's address can't be allowed: {why}."
                    )));
                }
            }
        }
        WantedConnection::Pattern(text) => match Permissions::check_pattern_for_terminal(&text) {
            Ok(pattern) => {
                let shown = pattern.write();
                (pattern, shown)
            }
            Err(why) => {
                return Err(AnswerOfPageTools::failed(format!(
                    "That pattern can't be allowed: {why}."
                )));
            }
        },
    };
    let permissions = this.needs.permissions.read(cx);
    if permissions.is_site_always_allowed(terminal, &pattern) {
        return Err(AnswerOfPageTools::worked(format!("already allowed: {shown_pattern}")));
    }
    let dialog = ConnectionDialog {
        terminal_id: terminal.terminal_id.clone(),
        pattern: shown_pattern.clone(),
    };
    Ok((pattern, shown_pattern, dialog))
}

async fn call_page_tool(
    this: &WeakEntity<PageToolsForTerminals>,
    terminal: &TerminalOfConfig,
    tab: &str,
    tool: &str,
    arguments: &str,
    cx: &mut AsyncApp,
) -> Option<AnswerOfPageTools> {
    let started = cx.background_executor().now();
    let called = this
        .update(cx, |this, cx| {
            let Some(id) = TabId::from_text(tab) else {
                return Err(AnswerOfPageTools::failed(NO_SUCH_TAB));
            };
            let browser = this.needs.browser.read(cx);
            let Some(tab) = browser.read_tab_store().tab(id) else {
                return Err(AnswerOfPageTools::failed(NO_SUCH_TAB));
            };
            let address = tab.url.clone();
            if has_untrusted_certificate(tab) {
                log_call(terminal, tool, &address, "refused: its certificate can't be trusted");
                return Err(AnswerOfPageTools::failed(CERTIFICATE_CAN_NOT_BE_TRUSTED));
            }
            let permissions = this.needs.permissions.read(cx);
            match permissions.terminal_may_use_address(terminal, &address, cx) {
                MayTerminalUseAddress::Yes => {}
                MayTerminalUseAddress::NoMoreBecauseTheTimeRanOut => {
                    return Err(AnswerOfPageTools::failed(TIME_RAN_OUT));
                }
                MayTerminalUseAddress::No => {
                    log_call(terminal, tool, &address, "refused: the terminal may not use that tab");
                    return Err(AnswerOfPageTools::failed(MAY_NOT_USE_THE_TAB));
                }
            }
            if tab.shows() != ShownInTab::WebPage || !browser.has_live_page(id) {
                return Err(AnswerOfPageTools::failed(
                    "That tab isn't loaded, so it has no tools. Ask the user to show it.",
                ));
            }
            if !is_allowed_name_of_tool(tool) {
                return Err(AnswerOfPageTools::failed("That page has no tool with that name."));
            }
            if !matches!(serde_json::from_str(arguments), Ok(Value::Object(_))) {
                return Err(AnswerOfPageTools::failed("The arguments must be a JSON object."));
            }
            let browser = this.needs.browser.clone();
            let called = browser.update(cx, |browser, cx| {
                browser.call_tool_of_page(id, &address, tool, arguments, cx)
            });
            Ok((called, address))
        })
        .ok()?;
    let (called, address) = match called {
        Ok(called) => called,
        Err(answer) => return Some(answer),
    };
    let result = called.await.unwrap_or_else(|_| Err("the tab closed".into()));
    let took = cx.background_executor().now() - started;
    let how = match &result {
        Ok(_) => "worked".to_string(),
        Err(problem) if problem.contains("longer than") || problem.contains("too busy") => {
            "took too long".to_string()
        }
        Err(_) => "failed".to_string(),
    };
    log_call(terminal, tool, &address, &format!("{} ms, {how}", took.as_millis()));
    Some(match result {
        Ok(text) => AnswerOfPageTools::worked(text),
        Err(problem) => AnswerOfPageTools::failed(problem),
    })
}

/// You went on past the warning: the page may not be the website's, whatever its address says.
fn has_untrusted_certificate(tab: &crate::tabs::Tab) -> bool {
    tab.certificate.as_ref().is_some_and(|certificate| certificate.problem.is_some())
}

/// Never the arguments, the result or the whole address.
fn log_call(terminal: &TerminalOfConfig, tool: &str, address: &str, how: &str) {
    let tool = match is_allowed_name_of_tool(tool) {
        true => tool,
        false => "a tool with a wrong name",
    };
    tracing::info!(
        "page tool: terminal \"{}\" called {tool} on {}, {how}",
        terminal.terminal_id,
        describe_host(address)
    );
}

/// Without `?…` and `#…`, which can hold secrets such as login codes.
fn cut_address(address: &str) -> String {
    address.split(['?', '#']).next().unwrap_or_default().to_string()
}

/// The host of an address or a pattern, for logs and the dialog.
fn describe_host(address: &str) -> String {
    let after_scheme = address.split_once("://").map_or(address, |(_, rest)| rest);
    let host = after_scheme.split(['/', '?', '#']).next().unwrap_or_default();
    let host = host.rsplit_once('@').map_or(host, |(_, host)| host);
    host.to_string()
}

/// Such as 14:32, in the Mac's time zone.
fn write_local_time_of_day(time: SystemTime) -> String {
    let seconds = time
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as libc::time_t;
    // SAFETY: localtime_r only writes into the struct we give it.
    unsafe {
        let mut parts: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&seconds, &mut parts).is_null() {
            return "soon".into();
        }
        format!("{:02}:{:02}", parts.tm_hour, parts.tm_min)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_can_hold_secrets_is_cut_and_logs_name_only_the_host() {
        assert_eq!(cut_address("https://a.example/p?code=1#x"), "https://a.example/p");
        assert_eq!(cut_address("https://a.example/p#x?y"), "https://a.example/p");
        assert_eq!(describe_host("https://user@github.com:443/a/b?c"), "github.com:443");
        assert_eq!(describe_host("http://localhost/*"), "localhost");
    }
}
