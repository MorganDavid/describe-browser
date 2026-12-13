//! What an agent can run in a terminal, such as `change-browse config-problems`. One half
//! runs there and asks the browser that is open. The other half is in that
//! browser, and hands it the questions. Neither knows the answers.

mod local_socket;
mod type_checker;

pub use local_socket::{Answer, Question, Request, listen_for_questions};

use anyhow::{Context as _, Result, bail, ensure};
use std::{
    ffi::OsString,
    path::{Path, PathBuf},
};
use type_checker::{TypeCheck, check_types};

const USAGE: &str = "usage: change-browse [config-problems | check | shot [file.png]] [--config <folder>]\n       \
     change-browse [--config <folder>] [--without-your-mods]";

/// Opens the browser with only the shipped mods and layout.
pub const WITHOUT_YOUR_MODS: &str = "--without-your-mods";

/// Nothing is wrong.
pub const ALL_IS_WELL: u8 = 0;
/// The browser answered, and something is wrong.
pub const SOMETHING_IS_WRONG: u8 = 1;
/// The question couldn't be answered in full, so nobody knows.
pub const COULD_NOT_TELL: u8 = 2;

#[derive(Debug, PartialEq)]
pub struct Arguments {
    /// Without one, the browser opens.
    pub command: Option<Command>,
    /// From `--config`.
    pub setup_folder: Option<PathBuf>,
    /// Only for opening the browser.
    pub without_your_mods: bool,
}

#[derive(Debug, PartialEq)]
pub enum Command {
    /// Prints what is wrong now with the mods, the layout and the types.
    ConfigProblems,
    /// Checks the types in your mods too.
    Check,
    /// Saves a picture of the window in this file, or else a temporary one.
    Shot(Option<PathBuf>),
}

pub fn understand_arguments(arguments: impl IntoIterator<Item = OsString>) -> Result<Arguments> {
    let mut arguments = arguments.into_iter();
    let mut setup_folder = None;
    let mut without_your_mods = false;
    let mut words = Vec::new();
    while let Some(argument) = arguments.next() {
        if argument == "--config" {
            let folder = arguments.next().map(PathBuf::from);
            ensure!(folder.is_some() && setup_folder.is_none(), USAGE);
            setup_folder = folder;
        } else if argument == WITHOUT_YOUR_MODS {
            without_your_mods = true;
        } else {
            words.push(argument);
        }
    }
    let command = match words.as_slice() {
        [] => None,
        [word] if word == "config-problems" => Some(Command::ConfigProblems),
        [word] if word == "check" => Some(Command::Check),
        [word] if word == "shot" => Some(Command::Shot(None)),
        [word, file] if word == "shot" && is_png(Path::new(file)) => {
            Some(Command::Shot(Some(file.into())))
        }
        _ => bail!(USAGE),
    };
    ensure!(command.is_none() || !without_your_mods, USAGE);
    Ok(Arguments {
        command,
        setup_folder,
        without_your_mods,
    })
}

fn is_png(file: &Path) -> bool {
    let extension = file.extension();
    extension.is_some_and(|extension| extension.eq_ignore_ascii_case("png"))
}

/// Runs a command, prints its answer and returns the exit code. TypeScript is
/// only needed to check types.
pub fn run_command(command: Command, setup_folder: &Path, typescript_folder: &Path) -> u8 {
    let ask_for_problems = || local_socket::ask(setup_folder, &Request::ConfigProblems);
    match command {
        Command::ConfigProblems => match ask_for_problems() {
            Ok(answer) => {
                println!("{}", answer.text);
                answer.exit_code
            }
            Err(error) => {
                eprintln!("{error:#}");
                COULD_NOT_TELL
            }
        },
        Command::Check => {
            // First, because the browser then writes the types of new data mods.
            let in_browser = ask_for_problems();
            let types = check_types(setup_folder, typescript_folder);
            let (text, exit_code) = combine_checks(types, in_browser);
            println!("{text}");
            exit_code
        }
        Command::Shot(file) => {
            let answer = local_socket::ask(setup_folder, &Request::Picture);
            match answer.and_then(|answer| save_picture(answer, file)) {
                Ok(file) => {
                    println!("{}", file.display());
                    ALL_IS_WELL
                }
                Err(error) => {
                    eprintln!("{error:#}");
                    COULD_NOT_TELL
                }
            }
        }
    }
}

/// This half saves it, not the browser. Otherwise an agent in a sandbox could
/// have the browser write anywhere.
fn save_picture(answer: Answer, file: Option<PathBuf>) -> Result<PathBuf> {
    ensure!(!answer.picture.is_empty(), answer.text);
    let file = file.unwrap_or_else(|| std::env::temp_dir().join("change-browse.png"));
    let file = std::path::absolute(file)?;
    std::fs::write(&file, answer.picture)
        .with_context(|| format!("could not write {}", file.display()))?;
    Ok(file)
}

/// If either half was skipped, nobody knows whether all is well.
fn combine_checks(types: TypeCheck, in_browser: Result<Answer>) -> (String, u8) {
    let (types, types_exit_code) = match types {
        TypeCheck::Mistakes(mistakes) if mistakes.is_empty() => {
            ("Types: no errors in your mods.".into(), ALL_IS_WELL)
        }
        TypeCheck::Mistakes(mistakes) => (
            format!("Types: errors in your mods.\n{}", mistakes.join("\n")),
            SOMETHING_IS_WRONG,
        ),
        TypeCheck::Skipped(reason) => (format!("Types: NOT CHECKED: {reason}."), COULD_NOT_TELL),
    };
    let (in_browser, browser_exit_code) = match in_browser {
        Ok(answer) => (answer.text, answer.exit_code),
        Err(error) => (format!("NOT CHECKED: {error:#}."), COULD_NOT_TELL),
    };
    (
        format!("{types}\n\nIn the browser: {in_browser}"),
        types_exit_code.max(browser_exit_code),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn understand(line: &str) -> Result<Arguments> {
        understand_arguments(line.split_whitespace().map(OsString::from))
    }

    #[test]
    fn the_folder_can_come_before_or_after_the_command() {
        for line in [
            "config-problems --config a/b",
            "--config a/b config-problems",
        ] {
            let arguments = understand(line).unwrap();
            assert_eq!(arguments.command, Some(Command::ConfigProblems));
            assert_eq!(arguments.setup_folder, Some("a/b".into()));
        }
        assert_eq!(understand("check").unwrap().command, Some(Command::Check));
        for (line, file) in [("shot", None), ("shot a.png", Some("a.png".into()))] {
            let command = understand(line).unwrap().command;
            assert_eq!(command, Some(Command::Shot(file)));
        }
        let nothing = Arguments {
            command: None,
            setup_folder: None,
            without_your_mods: false,
        };
        assert_eq!(understand("").unwrap(), nothing);
        let alone = understand("--config a/b --without-your-mods").unwrap();
        assert!(alone.without_your_mods && alone.command.is_none());
        for wrong in [
            "errors",
            "config-problems now",
            "check --without-your-mods",
            "shot a.txt",
            "--config",
            "--config a --config b",
        ] {
            assert!(understand(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn a_check_that_was_skipped_never_looks_like_success() {
        let answer = |exit_code| {
            let text = "the answer".into();
            Ok(Answer {
                text,
                exit_code,
                picture: Vec::new(),
            })
        };
        let no_mistakes = || TypeCheck::Mistakes(Vec::new());
        let mistake = || TypeCheck::Mistakes(vec!["a mistake".into()]);
        let skipped = || TypeCheck::Skipped("no Node".into());
        assert_eq!(combine_checks(no_mistakes(), answer(0)).1, ALL_IS_WELL);
        assert_eq!(combine_checks(mistake(), answer(0)).1, SOMETHING_IS_WRONG);
        assert_eq!(
            combine_checks(no_mistakes(), answer(1)).1,
            SOMETHING_IS_WRONG
        );

        // What could be checked is still there.
        let (text, exit_code) = combine_checks(skipped(), answer(1));
        assert_eq!(exit_code, COULD_NOT_TELL);
        assert!(text.contains("NOT CHECKED: no Node") && text.contains("the answer"));
        let not_running = Err(anyhow::anyhow!("not running"));
        let (text, exit_code) = combine_checks(mistake(), not_running);
        assert_eq!(exit_code, COULD_NOT_TELL);
        assert!(text.contains("a mistake") && text.contains("NOT CHECKED: not running"));
    }
}
