//! Runs the commands of site mods: programs on this Mac that a mod declares in `commandsOnThisMac`
//! of its `mod.json`, and that you allowed. The mod's background code asks with
//! `browser.runtime.sendNativeMessage("describe", { command, arguments })`. A website can't, and
//! can never choose the program. See plans/41-pages-run-commands-in-terminals-plan.md.
//!
//! Goes in: messages of site mods, with what each declares and where it runs, from the site mods
//! box. Whether a command is allowed, from the permissions box. The tab on screen, from the
//! browser, and whether the window is in front. A way to ask you, and a way to find and start
//! programs. Comes out: the answer for the mod, `{ exitCode, stdout, stderr }` or an error, what
//! you chose (to the permissions box), and log lines without arguments or output. Hidden: the
//! order of the checks, one question at a time, and how long it waits.

mod programs_on_this_mac;

use crate::{
    browser::Browser,
    page_questions::{AskAboutCommand, CommandChoice, CommandDialog},
    permissions::{CommandOfSiteMod, HowLongACommandMayRun, Permissions},
    site_mods::MessageOfSiteMod,
};
use futures::{FutureExt as _, channel::oneshot, future::LocalBoxFuture, select_biased};
use gpui::{AnyWindowHandle, App, AppContext as _, AsyncApp, Entity, WeakEntity};
pub use programs_on_this_mac::{LIMITS_OF_COMMANDS, ProgramsStartedWithoutAShell};
use serde_json::{Value, json};
use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
    rc::Rc,
    time::Duration,
};

/// How long a question waits for you. Then the dialog closes, and nothing is allowed.
pub const LONGEST_WAIT_FOR_THE_USER: Duration = Duration::from_secs(60);
/// How long a question waits behind the others, before its own 60 seconds.
pub const LONGEST_WAIT_BEHIND_OTHER_QUESTIONS: Duration = Duration::from_secs(4 * 60);

pub const NOT_A_COMMAND: &str = "Send { command: \"a name from commandsOnThisMac\", arguments: [\"text\", …] }.";
pub const NOT_ON_SCREEN: &str = "Commands only run for the tab on screen, in the window in front, on a site of this mod.";
pub const NOT_ALLOWED: &str = "The user didn't allow this command.";
pub const NO_ANSWER_IN_TIME: &str = "The user didn't answer within 60 seconds.";
pub const WAITED_TOO_LONG_FOR_THE_USER: &str =
    "The user was answering other questions, and didn't get to this one in time. Ask again later.";

/// What a program did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FinishedProgram {
    /// `None` if a signal ended it.
    pub exit_code: Option<i32>,
    /// Each up to [`LIMITS_OF_COMMANDS`], with what isn't text replaced.
    pub stdout: String,
    pub stderr: String,
}

/// Finds and starts programs. Tests have a fake one.
pub trait ProgramsOnThisMac {
    /// The whole path of a program as `commandsOnThisMac` names it: a whole path as it is, or
    /// a name in the `PATH` of your login shell.
    fn find_program(&self, program: &str) -> LocalBoxFuture<'static, Result<PathBuf, String>>;
    /// Without a shell: each argument arrives as it is. In your home folder, with the
    /// environment of your login shell, and no input. Stopped if it takes too long.
    fn run_program(
        &self,
        program: &Path,
        arguments: Vec<String>,
    ) -> LocalBoxFuture<'static, Result<FinishedProgram, String>>;
}

/// What the box needs, given once.
pub struct WhatCommandsOfSiteModsNeed {
    pub permissions: Entity<Permissions>,
    pub browser: Entity<Browser>,
    /// The name of the config in use, which stays the same until a restart.
    pub config: String,
    pub ask_about_command: AskAboutCommand,
    /// Where dialogs are shown, and which must be in front.
    pub window: AnyWindowHandle,
    pub programs: Rc<dyn ProgramsOnThisMac>,
}

pub struct CommandsOfSiteMods {
    needs: WhatCommandsOfSiteModsNeed,
    /// How to close the question that is on screen.
    open_question: Option<Box<dyn FnOnce()>>,
    /// Whether a question has the dialog now, or is about to show it.
    is_dialog_taken: bool,
    /// The questions that wait for the dialog, oldest first.
    waiting_for_the_dialog: VecDeque<oneshot::Sender<()>>,
}

/// A command, as the mod asked for it.
struct AskedCommand {
    name: String,
    arguments: Vec<String>,
}

impl CommandsOfSiteMods {
    pub fn new(needs: WhatCommandsOfSiteModsNeed, cx: &mut App) -> Entity<Self> {
        cx.new(|_| Self {
            needs,
            open_question: None,
            is_dialog_taken: false,
            waiting_for_the_dialog: VecDeque::new(),
        })
    }

    /// Each message by itself, so an open dialog or a slow program holds up nothing.
    pub fn answer(this: &Entity<Self>, message: MessageOfSiteMod, cx: &mut App) {
        let this = this.downgrade();
        cx.spawn(async move |cx| {
            let reply = message.reply.clone();
            let answer = answer_message(&this, message, cx).await;
            reply.give(answer.unwrap_or_else(|| Err("Describe is closing.".into())));
        })
        .detach();
    }

    /// `None` if the dialog is free: then it is this question's now.
    fn take_the_dialog_or_wait(&mut self) -> Option<oneshot::Receiver<()>> {
        if !self.is_dialog_taken {
            self.is_dialog_taken = true;
            return None;
        }
        let (turn, receiver) = oneshot::channel();
        self.waiting_for_the_dialog.push_back(turn);
        Some(receiver)
    }

    /// To the oldest question that still waits.
    fn pass_the_dialog_on(&mut self) {
        while let Some(next) = self.waiting_for_the_dialog.pop_front() {
            if next.send(()).is_ok() {
                return;
            }
        }
        self.is_dialog_taken = false;
    }
}

/// `None` if the browser has gone.
async fn answer_message(
    this: &WeakEntity<CommandsOfSiteMods>,
    message: MessageOfSiteMod,
    cx: &mut AsyncApp,
) -> Option<Result<String, String>> {
    let Some(asked) = understand_message(&message.message) else {
        return Some(Err(NOT_A_COMMAND.into()));
    };
    let mod_id = message.mod_id.clone();
    let Some(program) = message.commands.get(&asked.name).cloned() else {
        return Some(Err(format!(
            "{:?} isn't in commandsOnThisMac of this mod's mod.json.",
            asked.name
        )));
    };
    let log = |what: &str| tracing::info!("site mod {mod_id} asked to run {}: {what}", asked.name);
    let (programs, config) = this
        .read_with(cx, |this, _| (this.needs.programs.clone(), this.needs.config.clone()))
        .ok()?;
    let is_on_screen = is_a_site_of_the_mod_on_screen_in_front(this, &message, cx)?;
    if !is_on_screen {
        log("refused: its tab isn't on screen in front");
        return Some(Err(NOT_ON_SCREEN.into()));
    }
    let program = match programs.find_program(&program).await {
        Ok(program) => program,
        Err(why) => {
            log("its program wasn't found");
            return Some(Err(format!("The program of {:?} wasn't found: {why}.", asked.name)));
        }
    };
    let command = CommandOfSiteMod {
        config,
        mod_id: message.mod_id.clone(),
        command: asked.name.clone(),
        program: program.clone(),
    };
    if !is_allowed(this, &command, cx)? {
        let dialog = CommandDialog {
            title_of_mod: message.title_of_mod.clone(),
            program: program.display().to_string(),
        };
        if let Err(why) = ask_the_user(this, &command, dialog, cx).await? {
            log(&why);
            return Some(Err(match &*why {
                "no answer in time" => NO_ANSWER_IN_TIME.into(),
                "waited too long" => WAITED_TOO_LONG_FOR_THE_USER.into(),
                _ => NOT_ALLOWED.into(),
            }));
        }
    }
    let started = cx.background_executor().now();
    let finished = programs.run_program(&program, asked.arguments).await;
    let took = (cx.background_executor().now() - started).as_millis();
    Some(match finished {
        Ok(finished) => {
            let code = finished.exit_code.map_or("none".into(), |code| code.to_string());
            log(&format!("{took} ms, exit code {code}"));
            let answer = json!({
                "exitCode": finished.exit_code,
                "stdout": finished.stdout,
                "stderr": finished.stderr,
            });
            Ok(answer.to_string())
        }
        Err(why) => {
            log(&format!("{took} ms, failed"));
            Err(format!("{}: {why}.", program.display()))
        }
    })
}

/// Stands in for "only on a click", which is lost on the way to the background code.
fn is_a_site_of_the_mod_on_screen_in_front(
    this: &WeakEntity<CommandsOfSiteMods>,
    message: &MessageOfSiteMod,
    cx: &mut AsyncApp,
) -> Option<bool> {
    let (window, browser) = this
        .read_with(cx, |this, _| (this.needs.window, this.needs.browser.clone()))
        .ok()?;
    let is_in_front = window
        .update(cx, |_, window, _| window.is_window_active())
        .unwrap_or(false);
    let address = browser
        .read_with(cx, |browser, _| {
            let store = browser.read_tab_store();
            store.shown().and_then(|id| store.tab(id)).map(|tab| tab.url.clone())
        });
    Some(is_in_front && address.is_some_and(|address| message.sites.includes_address(&address)))
}

fn is_allowed(
    this: &WeakEntity<CommandsOfSiteMods>,
    command: &CommandOfSiteMod,
    cx: &mut AsyncApp,
) -> Option<bool> {
    this.read_with(cx, |this, cx| {
        this.needs
            .permissions
            .read(cx)
            .may_command_of_site_mod_run(command, cx)
    })
    .ok()
}

/// `Ok` if the user allowed it, now or while this waited. Otherwise what happened, for the log.
async fn ask_the_user(
    this: &WeakEntity<CommandsOfSiteMods>,
    command: &CommandOfSiteMod,
    dialog: CommandDialog,
    cx: &mut AsyncApp,
) -> Option<Result<(), String>> {
    let turn = this.update(cx, |this, _| this.take_the_dialog_or_wait()).ok()?;
    if let Some(turn) = turn {
        let mut turn = turn.fuse();
        let mut too_late = cx
            .background_executor()
            .timer(LONGEST_WAIT_BEHIND_OTHER_QUESTIONS)
            .fuse();
        select_biased! {
            _ = turn => {},
            _ = too_late => return Some(Err("waited too long".into())),
        }
    }
    // The user may have allowed it in the question before.
    if is_allowed(this, command, cx)? {
        this.update(cx, |this, _| this.pass_the_dialog_on()).ok();
        return Some(Ok(()));
    }
    let (ask, window) = this
        .read_with(cx, |this, _| (this.needs.ask_about_command.clone(), this.needs.window))
        .ok()?;
    let Ok(open) = window.update(cx, |_, window, _| ask(dialog, window)) else {
        this.update(cx, |this, _| this.pass_the_dialog_on()).ok();
        return None;
    };
    let mut choice = open.choice.fuse();
    this.update(cx, |this, _| this.open_question = Some(open.close)).ok()?;
    let mut too_late = cx.background_executor().timer(LONGEST_WAIT_FOR_THE_USER).fuse();
    let choice = select_biased! {
        choice = choice => Some(choice.unwrap_or(CommandChoice::DontAllow)),
        _ = too_late => None,
    };
    let answer = this
        .update(cx, |this, cx| {
            let close = this.open_question.take();
            let how_long = match choice {
                None => {
                    if let Some(close) = close {
                        close();
                    }
                    return Err("no answer in time".to_string());
                }
                Some(CommandChoice::DontAllow) => return Err("refused".into()),
                Some(CommandChoice::AllowUntilQuit) => HowLongACommandMayRun::UntilTheBrowserQuits,
                Some(CommandChoice::AllowForAWhile) => HowLongACommandMayRun::ForAWhile,
            };
            this.needs.permissions.update(cx, |permissions, cx| {
                permissions.allow_command_of_site_mod(command, how_long, cx)
            });
            Ok(())
        })
        .ok()?;
    this.update(cx, |this, _| this.pass_the_dialog_on()).ok();
    Some(answer)
}

/// `{ command: "name", arguments: ["text", …] }`. Without arguments, there are none.
fn understand_message(message: &str) -> Option<AskedCommand> {
    let Ok(Value::Object(message)) = serde_json::from_str(message) else {
        return None;
    };
    let name = message.get("command")?.as_str()?.to_string();
    let arguments = match message.get("arguments") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(arguments)) => {
            let texts = arguments.iter().map(|it| it.as_str().map(String::from));
            texts.collect::<Option<Vec<_>>>()?
        }
        Some(_) => return None,
    };
    Some(AskedCommand { name, arguments })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_names_a_command_and_a_list_of_texts() {
        let asked = understand_message(r#"{ "command": "openInZed", "arguments": ["a; rm -rf ~", "$(id)"] }"#).unwrap();
        assert_eq!((asked.name.as_str(), asked.arguments), ("openInZed", vec!["a; rm -rf ~".to_string(), "$(id)".into()]));
        assert!(understand_message(r#"{ "command": "x" }"#).unwrap().arguments.is_empty());
        for wrong in [r#""x""#, r#"{ "arguments": [] }"#, r#"{ "command": "x", "arguments": [1] }"#, r#"{ "command": "x", "arguments": "a b" }"#] {
            assert!(understand_message(wrong).is_none(), "{wrong}");
        }
    }
}
