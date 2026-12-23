//! What an agent can run in a terminal, such as `change-browse errors`. One half
//! runs there and asks the browser that is open. The other half is in that
//! browser, and hands it the questions. Neither knows the answers.

mod local_socket;

pub use local_socket::{Answer, Question, Request, listen_for_questions};

use anyhow::{Result, bail, ensure};
use std::{ffi::OsString, path::PathBuf};

const USAGE: &str = "usage: change-browse [errors] [--config <folder>]";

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
}

#[derive(Debug, PartialEq)]
pub enum Command {
    /// Prints what is wrong now.
    Errors,
}

pub fn understand_arguments(arguments: impl IntoIterator<Item = OsString>) -> Result<Arguments> {
    let mut arguments = arguments.into_iter();
    let mut setup_folder = None;
    let mut words = Vec::new();
    while let Some(argument) = arguments.next() {
        if argument == "--config" {
            let folder = arguments.next().map(PathBuf::from);
            ensure!(folder.is_some() && setup_folder.is_none(), USAGE);
            setup_folder = folder;
        } else {
            words.push(argument);
        }
    }
    let command = match words.as_slice() {
        [] => None,
        [word] if word == "errors" => Some(Command::Errors),
        _ => bail!(USAGE),
    };
    Ok(Arguments {
        command,
        setup_folder,
    })
}

/// Runs a command, prints its answer and returns the exit code.
pub fn run_command(command: Command, setup_folder: &std::path::Path) -> u8 {
    match command {
        Command::Errors => print_answer(local_socket::ask(setup_folder, &Request::Errors)),
    }
}

fn print_answer(answer: Result<Answer>) -> u8 {
    match answer {
        Ok(answer) => {
            println!("{}", answer.text);
            answer.exit_code
        }
        Err(error) => {
            eprintln!("{error:#}");
            COULD_NOT_TELL
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn understand(line: &str) -> Result<Arguments> {
        understand_arguments(line.split_whitespace().map(OsString::from))
    }

    #[test]
    fn the_folder_can_come_before_or_after_the_command() {
        for line in ["errors --config a/b", "--config a/b errors"] {
            let arguments = understand(line).unwrap();
            assert_eq!(arguments.command, Some(Command::Errors));
            assert_eq!(arguments.setup_folder, Some("a/b".into()));
        }
        let nothing = Arguments {
            command: None,
            setup_folder: None,
        };
        assert_eq!(understand("").unwrap(), nothing);
        for wrong in ["error", "errors now", "--config", "--config a --config b"] {
            assert!(understand(wrong).is_err(), "{wrong}");
        }
    }
}
