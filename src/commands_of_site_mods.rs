//! Runs the commands of site mods: programs on this Mac that a mod declares in `commandsOnThisMac`
//! of its `mod.json`, and that you allowed. The mod's background code asks with
//! `browser.runtime.sendNativeMessage("describe", { command, arguments })`. A website can't, and
//! can never choose the program. See plans/41-pages-run-commands-in-terminals-plan.md.
//!
//! Goes in: messages of site mods, with what each declares and where it runs, from the site mods
//! box. Whether a command is allowed or was refused, from the permissions box. The tab on
//! screen, from the browser, and whether the window is in front. A way to ask you, the line
//! that its sheet waits in, and a way to find, start and stop programs. The setup folder,
//! where no program may be. Comes out: the answer for the mod, `{ exitCode, stdout, stderr }`
//! or an error, what you chose (to the permissions box), and log lines without arguments or
//! output. Hidden: the order of the checks, and how long it waits.

mod programs_on_this_mac;

use crate::{
    browser::Browser,
    page_questions::{AskAboutCommand, CommandChoice, CommandDialog, IsWindowInFront, LineOfSheets},
    permissions::{
        CommandOfSiteMod, HowLongACommandMayRun, IdentityOfProgramFile, MayCommandOfSiteModRun,
        Permissions,
    },
    site_mods::MessageOfSiteMod,
};
use futures::{FutureExt as _, future::LocalBoxFuture, select_biased};
use gpui::{AnyWindowHandle, App, AppContext as _, AsyncApp, Entity, WeakEntity};
pub use programs_on_this_mac::{LIMITS_OF_COMMANDS, ProgramsStartedWithoutAShell};
use serde_json::{Value, json};
use std::{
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
pub const REFUSED_UNTIL_THE_BROWSER_QUITS: &str = "The user chose Don't Allow for this command, so it is refused without asking until they quit Describe.";
pub const NO_ANSWER_IN_TIME: &str = "The user didn't answer within 60 seconds.";
pub const WAITED_TOO_LONG_FOR_THE_USER: &str =
    "The user was answering other questions, and didn't get to this one in time. Ask again later.";
pub const PROGRAM_IN_THE_SETUP_FOLDER: &str = "A program in the setup folder can't be run, because whatever edits the setup could change it. Install it somewhere else, such as /usr/local/bin, and name that.";
pub const PROGRAM_CHANGED: &str = "The program's file changed after the user was asked, so it didn't run. Send the message again: the user is asked about the file that is there now.";

/// What a program did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FinishedProgram {
    /// `None` if a signal ended it.
    pub exit_code: Option<i32>,
    /// Each up to [`LIMITS_OF_COMMANDS`], with what isn't text replaced.
    pub stdout: String,
    pub stderr: String,
}

/// A program as it was found: its own file, after every link, and which file that was.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoundProgram {
    pub path: PathBuf,
    pub identity: IdentityOfProgramFile,
}

/// Finds, starts and stops programs. Tests have a fake one.
pub trait ProgramsOnThisMac {
    /// The program's own file, as `commandsOnThisMac` names it: a whole path, or a name in the
    /// `PATH` of your login shell, followed through every link.
    fn find_program(&self, program: &str) -> LocalBoxFuture<'static, Result<FoundProgram, String>>;
    /// Without a shell: each argument arrives as it is. In your home folder, with the
    /// environment of your login shell, and no input. Stopped if it takes too long. Fails with
    /// [`PROGRAM_CHANGED`] if its file isn't the one that was found any more.
    fn run_program(
        &self,
        program: &FoundProgram,
        arguments: Vec<String>,
    ) -> LocalBoxFuture<'static, Result<FinishedProgram, String>>;
    /// When the browser quits: each program that still runs, with what it started.
    fn stop_every_running_program(&self);
}

/// What the box needs, given once.
pub struct WhatCommandsOfSiteModsNeed {
    pub permissions: Entity<Permissions>,
    pub browser: Entity<Browser>,
    /// The name of the config in use, which stays the same until a restart.
    pub config: String,
    /// No program in it runs.
    pub setup_folder: PathBuf,
    pub ask_about_command: AskAboutCommand,
    /// Shared with the other questions that show a sheet.
    pub line_of_sheets: LineOfSheets,
    /// Where dialogs are shown, and which must be in front.
    pub window: AnyWindowHandle,
    pub is_window_in_front: IsWindowInFront,
    pub programs: Rc<dyn ProgramsOnThisMac>,
}

pub struct CommandsOfSiteMods {
    needs: WhatCommandsOfSiteModsNeed,
}

/// A command, as the mod asked for it.
struct AskedCommand {
    name: String,
    arguments: Vec<String>,
}

impl CommandsOfSiteMods {
    pub fn new(needs: WhatCommandsOfSiteModsNeed, cx: &mut App) -> Entity<Self> {
        let programs = needs.programs.clone();
        cx.on_app_quit(move |_| {
            programs.stop_every_running_program();
            async {}
        })
        .detach();
        cx.new(|_| Self { needs })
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
    let (programs, config, setup_folder) = this
        .read_with(cx, |this, _| {
            let needs = &this.needs;
            (needs.programs.clone(), needs.config.clone(), needs.setup_folder.clone())
        })
        .ok()?;
    if !is_a_site_of_the_mod_on_screen_in_front(this, &message, cx)? {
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
    if is_inside_folder(&program.path, &setup_folder) {
        log("refused: its program is in the setup folder");
        return Some(Err(PROGRAM_IN_THE_SETUP_FOLDER.into()));
    }
    let command = CommandOfSiteMod {
        config,
        mod_id: message.mod_id.clone(),
        command: asked.name.clone(),
        program: program.path.clone(),
        identity_of_program_file: program.identity,
    };
    match may_run(this, &command, cx)? {
        MayCommandOfSiteModRun::Yes => {}
        MayCommandOfSiteModRun::NoBecauseTheUserRefusedIt => {
            log("refused: the user chose Don't Allow before");
            return Some(Err(REFUSED_UNTIL_THE_BROWSER_QUITS.into()));
        }
        MayCommandOfSiteModRun::AskTheUser => {
            let dialog = CommandDialog {
                title_of_mod: message.title_of_mod.clone(),
                program: program.path.display().to_string(),
            };
            if let Err(why) = ask_the_user(this, &message, &command, dialog, cx).await? {
                log(why.for_the_log());
                return Some(Err(why.for_the_mod().into()));
            }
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
        Err(why) if why == PROGRAM_CHANGED => {
            log("refused: its program's file changed after the user was asked");
            Err(why)
        }
        Err(why) => {
            log(&format!("{took} ms, failed"));
            Err(format!("{}: {why}.", program.path.display()))
        }
    })
}

/// Both as they are on disk, after every link.
fn is_inside_folder(file: &Path, folder: &Path) -> bool {
    let folder = folder.canonicalize().unwrap_or_else(|_| folder.to_path_buf());
    file.starts_with(&folder)
}

/// Stands in for "only on a click", which is lost on the way to the background code.
fn is_a_site_of_the_mod_on_screen_in_front(
    this: &WeakEntity<CommandsOfSiteMods>,
    message: &MessageOfSiteMod,
    cx: &mut AsyncApp,
) -> Option<bool> {
    let (window, is_window_in_front, browser) = this
        .read_with(cx, |this, _| {
            let needs = &this.needs;
            (needs.window, needs.is_window_in_front.clone(), needs.browser.clone())
        })
        .ok()?;
    let is_in_front = window
        .update(cx, |_, window, _| is_window_in_front(window))
        .unwrap_or(false);
    let address = browser
        .read_with(cx, |browser, _| {
            let store = browser.read_tab_store();
            store.shown().and_then(|id| store.tab(id)).map(|tab| tab.url.clone())
        });
    Some(is_in_front && address.is_some_and(|address| message.sites.includes_address(&address)))
}

fn may_run(
    this: &WeakEntity<CommandsOfSiteMods>,
    command: &CommandOfSiteMod,
    cx: &mut AsyncApp,
) -> Option<MayCommandOfSiteModRun> {
    this.read_with(cx, |this, cx| {
        this.needs
            .permissions
            .read(cx)
            .may_command_of_site_mod_run(command, cx)
    })
    .ok()
}

/// Why a command that was asked about doesn't run.
enum WhyTheUserDidNotAllow {
    Refused,
    NoAnswerInTime,
    WaitedTooLongInLine,
    NoLongerOnScreen,
    /// Such as with its window. Not remembered.
    ClosedWithoutAnAnswer,
}

impl WhyTheUserDidNotAllow {
    fn for_the_mod(&self) -> &'static str {
        match self {
            Self::Refused => REFUSED_UNTIL_THE_BROWSER_QUITS,
            Self::NoAnswerInTime => NO_ANSWER_IN_TIME,
            Self::WaitedTooLongInLine => WAITED_TOO_LONG_FOR_THE_USER,
            Self::NoLongerOnScreen => NOT_ON_SCREEN,
            Self::ClosedWithoutAnAnswer => "The dialog closed before the user answered.",
        }
    }

    fn for_the_log(&self) -> &'static str {
        match self {
            Self::Refused => "refused",
            Self::NoAnswerInTime => "no answer in time",
            Self::WaitedTooLongInLine => "waited too long behind other questions",
            Self::NoLongerOnScreen => "refused: its tab left the screen while it waited",
            Self::ClosedWithoutAnAnswer => "the dialog closed without an answer",
        }
    }
}

/// `Ok` if the user allowed it, now or while this waited in line.
async fn ask_the_user(
    this: &WeakEntity<CommandsOfSiteMods>,
    message: &MessageOfSiteMod,
    command: &CommandOfSiteMod,
    dialog: CommandDialog,
    cx: &mut AsyncApp,
) -> Option<Result<(), WhyTheUserDidNotAllow>> {
    let line = this.read_with(cx, |this, _| this.needs.line_of_sheets.clone()).ok()?;
    let executor = cx.background_executor().clone();
    let Some(turn) = line.wait_for_a_turn(LONGEST_WAIT_BEHIND_OTHER_QUESTIONS, &executor).await else {
        return Some(Err(WhyTheUserDidNotAllow::WaitedTooLongInLine));
    };
    // Much may have changed while it waited, such as the user answering about it.
    if !is_a_site_of_the_mod_on_screen_in_front(this, message, cx)? {
        return Some(Err(WhyTheUserDidNotAllow::NoLongerOnScreen));
    }
    match may_run(this, command, cx)? {
        MayCommandOfSiteModRun::Yes => return Some(Ok(())),
        MayCommandOfSiteModRun::NoBecauseTheUserRefusedIt => {
            return Some(Err(WhyTheUserDidNotAllow::Refused));
        }
        MayCommandOfSiteModRun::AskTheUser => {}
    }
    let (ask, window) = this
        .read_with(cx, |this, _| (this.needs.ask_about_command.clone(), this.needs.window))
        .ok()?;
    let open = window.update(cx, |_, window, _| ask(dialog, window)).ok()?;
    let mut choice = open.choice.fuse();
    let mut too_late = cx.background_executor().timer(LONGEST_WAIT_FOR_THE_USER).fuse();
    let choice = select_biased! {
        choice = choice => choice.ok(),
        _ = too_late => {
            (open.close)();
            return Some(Err(WhyTheUserDidNotAllow::NoAnswerInTime));
        }
    };
    let answer = this
        .update(cx, |this, cx| {
            let permissions = this.needs.permissions.clone();
            let how_long = match choice {
                // The dialog went away without a press, such as with its window.
                None => return Err(WhyTheUserDidNotAllow::ClosedWithoutAnAnswer),
                Some(CommandChoice::DontAllow) => {
                    permissions.update(cx, |permissions, cx| {
                        permissions.refuse_command_of_site_mod_until_the_browser_quits(command, cx)
                    });
                    return Err(WhyTheUserDidNotAllow::Refused);
                }
                Some(CommandChoice::AllowUntilQuit) => HowLongACommandMayRun::UntilTheBrowserQuits,
                Some(CommandChoice::AllowForAWhile) => HowLongACommandMayRun::ForAWhile,
            };
            permissions.update(cx, |permissions, cx| {
                permissions.allow_command_of_site_mod(command, how_long, cx)
            });
            Ok(())
        })
        .ok()?;
    drop(turn);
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
