//! What a website asks of you: to read a message, to agree, to type something, to choose
//! files, to say where a download goes, or to let it use your camera and microphone. It shows
//! the dialogs of the system, one at a time. GPUI has those for every system, except one with
//! a text field, which [`AskForText`] shows. And whether an agent in a terminal may use page
//! tools on a site, which [`AskAboutConnection`] shows, whether it may do anything in a page,
//! which [`AskAboutFullPageAccess`] shows, and whether a site mod may run a program, which
//! [`AskAboutCommand`] shows. Those three wait in one [`LineOfSheets`], so that only one is on
//! the window at a time.

mod line_of_sheets;
mod native_choice_dialogs;
mod native_text_dialog;

use futures::{Stream, StreamExt, channel::oneshot};
use gpui::{App, AsyncWindowContext, PathPromptOptions, PromptButton, PromptLevel, Window};
pub use line_of_sheets::{LineOfSheets, TurnAtTheSheet};
pub use native_choice_dialogs::{
    ask_about_command_with_appkit, ask_about_connection_with_appkit,
    ask_about_full_page_access_with_appkit, is_window_in_front_with_appkit,
};
pub use native_text_dialog::ask_for_text_with_appkit;
use std::{path::PathBuf, rc::Rc};

/// A website chooses how long its messages are, and a dialog has to fit on the screen.
const MOST_CHARACTERS: usize = 1_000;
const MOST_LINES: usize = 20;

/// One question, from a page that waits for the answer.
pub struct PageQuestion {
    /// Who asks, such as `example.com`. Empty if it has no address, like a page that was
    /// written by a mod.
    pub site: String,
    pub asks: Asks,
}

pub enum Asks {
    /// `alert()` of a website.
    ReadMessage {
        message: String,
        answer: WaitingAnswer<()>,
    },
    /// `confirm()` of a website.
    Agree {
        message: String,
        answer: WaitingAnswer<bool>,
    },
    /// `prompt()` of a website.
    TypeText {
        message: String,
        /// What the field has at first.
        default_text: String,
        /// `None` if you canceled.
        answer: WaitingAnswer<Option<String>>,
    },
    ChooseFiles {
        can_be_several: bool,
        can_be_folders: bool,
        /// None means that you chose nothing.
        answer: WaitingAnswer<Vec<PathBuf>>,
    },
    /// Where a download goes.
    ChooseWhereToSave {
        /// Where the dialog starts.
        folder: PathBuf,
        file_name: String,
        /// None means that you canceled. If there is such a file, you chose to replace it.
        answer: WaitingAnswer<Option<PathBuf>>,
    },
    /// This is only about the website. The system asks by itself whether the browser may use
    /// them at all.
    UseDevices {
        devices: Devices,
        answer: WaitingAnswer<bool>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Devices {
    Camera,
    Microphone,
    CameraAndMicrophone,
}

type Reply<Answer> = Box<dyn FnOnce(Answer)>;

/// A dialog with a text field, on the window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextDialog {
    pub title: String,
    pub message: String,
    pub default_text: String,
}

/// Shows the dialog, and gives what you typed, or `None` if you canceled. GPUI's dialogs have
/// no text field.
pub type AskForText = Rc<dyn Fn(TextDialog, &mut Window) -> oneshot::Receiver<Option<String>>>;

/// Whether an agent in a terminal may use page tools on a site. Nothing in it comes from the
/// agent, except the pattern, which was checked: a dialog that shows an agent's words could be
/// made to lie.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConnectionDialog {
    /// As `layout.json` names it.
    pub terminal_id: String,
    /// Checked already: one website, and no spaces or control characters.
    pub pattern: String,
}

/// What the user pressed. Return and Escape are Don't Allow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnectionChoice {
    AlwaysAllow,
    AllowForAWhile,
    DontAllow,
    DontAskAgain,
}

pub const ALWAYS_ALLOW: &str = "Always Allow";
pub const ALLOW_FOR_A_WHILE: &str = "Allow for 5 Minutes";
pub const DONT_ALLOW: &str = "Don't Allow";
pub const DONT_ASK_AGAIN: &str = "Don't Ask Again";

/// A connection dialog that is open on the window.
pub struct OpenConnectionDialog {
    /// Canceled, or Don't Allow, if the dialog went away without a press.
    pub choice: oneshot::Receiver<ConnectionChoice>,
    /// Closes it without a choice, such as when nobody answered in time.
    pub close: Box<dyn FnOnce()>,
}

/// Shows the dialog, in front of the window. Tests have a fake one.
pub type AskAboutConnection = Rc<dyn Fn(ConnectionDialog, &mut Window) -> OpenConnectionDialog>;

/// What the dialog says.
pub fn describe_connection_dialog(dialog: &ConnectionDialog) -> (String, String) {
    let title = "An agent wants access to a page".to_string();
    let message = format!(
        "The agent will be able to read and write to the page, as you.\n\nPattern: {}",
        dialog.pattern
    );
    (title, message)
}

/// Whether an agent in a terminal may do anything in one tab, on one site, for 15 minutes.
/// Nothing in it comes from the agent, and from the page only its address: never its title.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FullPageAccessDialog {
    /// As `layout.json` names it.
    pub terminal_id: String,
    /// The host, with its port if it names one, such as `github.com`.
    pub host: String,
    /// Of the tab, without `?…` and `#…`, and cut already so that it fits.
    pub address: String,
}

/// What the user pressed. Return and Escape are Don't Allow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FullPageAccessChoice {
    AllowFor15Minutes,
    DontAllow,
}

pub const ALLOW_FOR_15_MINUTES: &str = "Allow for 15 Minutes";

/// A dialog about full page access that is open on the window.
pub struct OpenFullPageAccessDialog {
    /// Canceled, or Don't Allow, if the dialog went away without a press.
    pub choice: oneshot::Receiver<FullPageAccessChoice>,
    /// Closes it without a choice, such as when nobody answered in time.
    pub close: Box<dyn FnOnce()>,
}

/// Shows the dialog, in front of the window. Tests have a fake one.
pub type AskAboutFullPageAccess =
    Rc<dyn Fn(FullPageAccessDialog, &mut Window) -> OpenFullPageAccessDialog>;

/// What the dialog says.
pub fn describe_full_page_access_dialog(dialog: &FullPageAccessDialog) -> (String, String) {
    let title = "Full page access for debugging".to_string();
    let message = format!(
        "The agent in the terminal “{}” will be able to read everything on {} and do anything \
         there that you can, as you, for 15 minutes. Only in the tab that is at:\n\n{}",
        dialog.terminal_id, dialog.host, dialog.address
    );
    (title, message)
}

/// Whether a site mod may run a program that its `mod.json` declares. Nothing in it comes from
/// the page or from the mod's message: a dialog that shows a website's words could be made to
/// lie.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandDialog {
    /// From its `mod.json`, or its ID. One short line.
    pub title_of_mod: String,
    /// The whole path.
    pub program: String,
}

/// What the user pressed. Return and Escape are Don't Allow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommandChoice {
    AllowUntilQuit,
    AllowForAWhile,
    DontAllow,
}

pub const ALLOW_UNTIL_QUIT: &str = "Allow Until Quit";

/// A command dialog that is open on the window.
pub struct OpenCommandDialog {
    /// Canceled, or Don't Allow, if the dialog went away without a press.
    pub choice: oneshot::Receiver<CommandChoice>,
    /// Closes it without a choice, such as when nobody answered in time.
    pub close: Box<dyn FnOnce()>,
}

/// Shows the dialog, in front of the window. Tests have a fake one.
pub type AskAboutCommand = Rc<dyn Fn(CommandDialog, &mut Window) -> OpenCommandDialog>;

/// Whether the window is the one in front, in the app in front. One of these sheets on it
/// doesn't change that, although the sheet takes the keys. Tests have a fake one.
pub type IsWindowInFront = Rc<dyn Fn(&Window) -> bool>;

/// Programs that can run any other program, so allowing them allows everything.
const PROGRAMS_THAT_RUN_ANYTHING: [&str; 16] = [
    "bash", "sh", "zsh", "fish", "dash", "ksh", "tcsh", "csh", "osascript", "env", "python",
    "python3", "node", "perl", "ruby", "open",
];

/// What the dialog says.
pub fn describe_command_dialog(dialog: &CommandDialog) -> (String, String) {
    let title = format!("“{}” wants to run a program", dialog.title_of_mod);
    let mut message = format!(
        "The site mod will run {} with arguments it chooses, and read what it prints.",
        dialog.program
    );
    if can_program_run_anything(&dialog.program) {
        message.push_str("\n\nThis program can run any other program, so the mod could do anything you can.");
    }
    message.push_str("\n\nDon't Allow refuses it until you quit Describe.");
    (title, message)
}

/// By the name of its file, without a version such as the 3.12 of `python3.12`.
fn can_program_run_anything(program: &str) -> bool {
    let name = program.rsplit('/').next().unwrap_or_default();
    let without_version = name.trim_end_matches(|letter: char| letter.is_ascii_digit() || letter == '.');
    PROGRAMS_THAT_RUN_ANYTHING.contains(&name) || PROGRAMS_THAT_RUN_ANYTHING.contains(&without_version)
}

/// Answers a page exactly once. If this is dropped, the answer is the one that gives the
/// website nothing: no, or no files.
pub struct WaitingAnswer<Answer: Default> {
    reply: Option<Reply<Answer>>,
}

impl<Answer: Default> WaitingAnswer<Answer> {
    pub fn new(reply: impl FnOnce(Answer) + 'static) -> Self {
        Self {
            reply: Some(Box::new(reply)),
        }
    }

    pub fn give(mut self, answer: Answer) {
        if let Some(reply) = self.reply.take() {
            reply(answer);
        }
    }
}

impl<Answer: Default> Drop for WaitingAnswer<Answer> {
    fn drop(&mut self) {
        if let Some(reply) = self.reply.take() {
            reply(Answer::default());
        }
    }
}

/// Asks you each question, until the window closes. The next one waits, so that a website
/// can't cover the screen with dialogs.
pub fn ask_questions_of_pages(
    mut questions: impl Stream<Item = PageQuestion> + Unpin + 'static,
    ask_for_text: AskForText,
    window: &mut Window,
    cx: &mut App,
) {
    window
        .spawn(cx, async move |cx| {
            while let Some(question) = questions.next().await {
                ask(question, &ask_for_text, cx).await;
            }
        })
        .detach();
}

async fn ask(
    PageQuestion { site, asks }: PageQuestion,
    ask_for_text: &AskForText,
    cx: &mut AsyncWindowContext,
) {
    let site = match site.is_empty() {
        true => "This page".into(),
        false => site,
    };
    match asks {
        Asks::ReadMessage { message, answer } => {
            let title = format!("{site} says");
            show_dialog(&title, &message, &[PromptButton::ok("OK")], cx).await;
            answer.give(());
        }
        Asks::Agree { message, answer } => {
            let title = format!("{site} asks");
            let buttons = [PromptButton::ok("OK"), PromptButton::cancel("Cancel")];
            answer.give(show_dialog(&title, &message, &buttons, cx).await == Some(0));
        }
        Asks::TypeText {
            message,
            default_text,
            answer,
        } => {
            let dialog = TextDialog {
                title: format!("{site} asks"),
                message: shorten(&message),
                default_text,
            };
            let Ok(typed) = cx.update(|window, _| ask_for_text(dialog, window)) else {
                return; // The window has closed.
            };
            answer.give(typed.await.ok().flatten());
        }
        Asks::UseDevices { devices, answer } => {
            let devices = match devices {
                Devices::Camera => "camera",
                Devices::Microphone => "microphone",
                Devices::CameraAndMicrophone => "camera and microphone",
            };
            let title = format!("{site} wants to use your {devices}");
            let buttons = [
                PromptButton::ok("Allow"),
                PromptButton::cancel("Don't Allow"),
            ];
            answer.give(show_dialog(&title, "", &buttons, cx).await == Some(0));
        }
        Asks::ChooseWhereToSave {
            folder,
            file_name,
            answer,
        } => {
            let Ok(chosen) = cx.update(|_, cx| cx.prompt_for_new_path(&folder, Some(&file_name)))
            else {
                return; // The window has closed.
            };
            match chosen.await {
                Ok(Ok(file)) => answer.give(file),
                Ok(Err(error)) => eprintln!("could not ask where to save a file: {error:#}"),
                Err(_) => {}
            }
        }
        Asks::ChooseFiles {
            can_be_several,
            can_be_folders,
            answer,
        } => {
            let options = PathPromptOptions {
                files: true,
                directories: can_be_folders,
                multiple: can_be_several,
                prompt: None,
            };
            let Ok(chosen) = cx.update(|_, cx| cx.prompt_for_paths(options)) else {
                return; // The window has closed.
            };
            match chosen.await {
                Ok(Ok(files)) => answer.give(files.unwrap_or_default()),
                Ok(Err(error)) => eprintln!("could not ask for files: {error:#}"),
                Err(_) => {}
            }
        }
    }
}

/// Returns which button was pressed, or `None` if the window closed first.
async fn show_dialog(
    title: &str,
    message: &str,
    buttons: &[PromptButton],
    cx: &mut AsyncWindowContext,
) -> Option<usize> {
    let message = shorten(message);
    let message = (!message.is_empty()).then_some(&*message);
    let pressed =
        cx.update(|window, cx| window.prompt(PromptLevel::Info, title, message, buttons, cx));
    pressed.ok()?.await.ok()
}

fn shorten(message: &str) -> String {
    let lines: Vec<_> = message.lines().take(MOST_LINES).collect();
    let mut short: String = lines.join("\n").chars().take(MOST_CHARACTERS).collect();
    if short.len() < message.trim_end().len() {
        short.push('…');
    }
    short
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, rc::Rc};

    #[test]
    fn the_connection_dialog_names_only_the_checked_pattern() {
        let dialog = ConnectionDialog {
            terminal_id: "main".into(),
            pattern: "https://example.com/*".into(),
        };
        let (title, message) = describe_connection_dialog(&dialog);
        assert_eq!(title, "An agent wants access to a page");
        assert_eq!(
            message,
            "The agent will be able to read and write to the page, as you.\n\nPattern: https://example.com/*"
        );
    }

    #[test]
    fn the_dialog_about_full_page_access_says_what_the_agent_can_do() {
        let dialog = FullPageAccessDialog {
            terminal_id: "main".into(),
            host: "github.com".into(),
            address: "https://github.com/a/b/pull/1".into(),
        };
        let (title, message) = describe_full_page_access_dialog(&dialog);
        assert_eq!(title, "Full page access for debugging");
        assert_eq!(
            message,
            "The agent in the terminal “main” will be able to read everything on github.com and do anything there that you can, as you, for 15 minutes. Only in the tab that is at:\n\nhttps://github.com/a/b/pull/1"
        );
    }

    #[test]
    fn the_command_dialog_names_the_mod_and_the_whole_program() {
        let dialog = |program: &str| CommandDialog {
            title_of_mod: "Open in Zed".into(),
            program: program.into(),
        };
        let (title, message) = describe_command_dialog(&dialog("/usr/local/bin/zed"));
        assert_eq!(title, "“Open in Zed” wants to run a program");
        assert_eq!(
            message,
            "The site mod will run /usr/local/bin/zed with arguments it chooses, and read what it prints.\n\nDon't Allow refuses it until you quit Describe."
        );
        let warning = "so the mod could do anything you can.";
        for anything in ["/bin/bash", "/opt/homebrew/Cellar/python@3.12/3.12.1/bin/python3.12", "/usr/bin/perl5.34"] {
            let (_, message) = describe_command_dialog(&dialog(anything));
            assert!(message.contains(warning), "{message}");
        }
        let (_, message) = describe_command_dialog(&dialog("/usr/local/bin/bashful"));
        assert!(!message.contains(warning), "{message}");
    }

    #[test]
    fn an_answer_that_never_comes_is_no() {
        let heard: Rc<RefCell<Vec<bool>>> = Rc::default();
        let wait = || {
            let heard = heard.clone();
            WaitingAnswer::new(move |answer| heard.borrow_mut().push(answer))
        };
        drop(wait());
        wait().give(true);
        assert_eq!(*heard.borrow(), [false, true]);
    }

    #[test]
    fn a_long_message_fits_on_the_screen() {
        assert_eq!(shorten("Are you sure?\nReally?"), "Are you sure?\nReally?");
        assert_eq!(shorten(&"a".repeat(5_000)).chars().count(), 1_001);
        assert_eq!(shorten(&"a\n".repeat(5_000)).lines().count(), 20);
    }
}
