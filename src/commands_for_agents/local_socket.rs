//! How the two halves talk: through a file that only you can open, never over a
//! network. Each setup folder has its own, so two browsers don't mix.

use super::COULD_NOT_TELL;
use anyhow::{Context as _, Result, bail, ensure};
use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use serde::{Deserialize, Serialize};
use std::{
    ffi::{CStr, OsStr},
    fs::{self, DirBuilder, Permissions},
    io::{BufRead, BufReader, ErrorKind, Read, Write},
    net::Shutdown,
    os::unix::{
        ffi::OsStrExt,
        fs::{DirBuilderExt, PermissionsExt},
        net::{UnixListener, UnixStream},
    },
    path::{Path, PathBuf},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

/// A mod that never finishes loading is stopped after 10 seconds, and there may
/// be a few.
const LONGEST_WAIT: Duration = Duration::from_secs(60);
const TIME_BEFORE_SAYING_WE_WAIT: Duration = Duration::from_secs(3);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Request {
    /// What is wrong now with the mods, the layout and the types?
    ConfigProblems,
    /// What does the window look like?
    Picture,
    /// From `describe-browser mcp`, with the secret of the terminal it runs in: the tabs that
    /// the terminal sees, with the tools of those it may use.
    ListTabs { secret: String },
    /// Asks the user whether the terminal may use a tab's address, or a pattern. Exactly one.
    RequestConnection {
        secret: String,
        tab: Option<String>,
        pattern: Option<String>,
    },
    /// Calls a tool of a page. The arguments are a JSON object, as text.
    CallPageTool {
        secret: String,
        tab: String,
        tool: String,
        arguments: String,
    },
    /// The text of a skill of a site mod that is on, by its name. With the tab on screen at
    /// the end, if asked, for an MCP prompt.
    ReadSkill {
        secret: String,
        name: String,
        with_the_tab_on_screen: bool,
    },
    /// The name and description of every skill of the site mods that are on, for MCP prompts.
    ListSkills { secret: String },
    /// Asks the user for full access to a tab for 15 minutes, to debug a site mod.
    RequestFullPageAccessForDebugging { secret: String, tab: String },
    /// Runs the body of an async function in a page. Only with full page access.
    RunScriptInPage {
        secret: String,
        tab: String,
        script: String,
    },
    /// What a page shows now, in the answer's picture. Only with full page access.
    TakeScreenshotOfPage { secret: String, tab: String },
}

impl Request {
    /// Those are answered on a channel of their own, each by itself, because they can wait for
    /// the user or a page.
    pub fn is_about_pages(&self) -> bool {
        match self {
            Self::ConfigProblems | Self::Picture => false,
            Self::ListTabs { .. }
            | Self::RequestConnection { .. }
            | Self::CallPageTool { .. }
            | Self::ReadSkill { .. }
            | Self::ListSkills { .. }
            | Self::RequestFullPageAccessForDebugging { .. }
            | Self::RunScriptInPage { .. }
            | Self::TakeScreenshotOfPage { .. } => true,
        }
    }
}

/// What agents ask, in two lines: one at a time about the browser, and each by itself about
/// pages.
pub struct QuestionsFromAgents {
    pub about_the_browser: UnboundedReceiver<Question>,
    pub about_pages: UnboundedReceiver<Question>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Answer {
    /// Printed as it is.
    pub text: String,
    pub exit_code: u8,
    /// A PNG file, or nothing. It follows the rest as it is, because it is long.
    #[serde(skip)]
    pub picture: Vec<u8>,
}

/// Something an agent wants to know. Dropping it says that nobody can answer.
pub struct Question {
    pub request: Request,
    answer: mpsc::Sender<Answer>,
}

impl Question {
    pub fn new(request: Request) -> (Self, mpsc::Receiver<Answer>) {
        let (answer, receiver) = mpsc::channel();
        (Self { request, answer }, receiver)
    }

    pub fn answer(self, answer: Answer) {
        // Fails only if whoever asked has stopped waiting.
        self.answer.send(answer).ok();
    }
}

/// Receives questions about this setup folder for as long as the app runs.
pub fn listen_for_questions(setup_folder: &Path) -> Result<QuestionsFromAgents> {
    // Otherwise its real path isn't known yet.
    fs::create_dir_all(setup_folder)
        .with_context(|| format!("could not create {}", setup_folder.display()))?;
    listen_at(&find_socket(setup_folder)?)
}

fn listen_at(socket: &Path) -> Result<QuestionsFromAgents> {
    if UnixStream::connect(socket).is_ok() {
        bail!(
            "another browser is open with the same setup folder, so commands such as \
             `config-problems` will ask that one"
        );
    }
    // Left behind by a browser that has quit.
    fs::remove_file(socket).ok();
    let listener = UnixListener::bind(socket)
        .with_context(|| format!("could not listen at {}", socket.display()))?;
    fs::set_permissions(socket, Permissions::from_mode(0o600))?;
    let (about_the_browser, receiver) = unbounded();
    let (about_pages, receiver_about_pages) = unbounded();
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let questions = (about_the_browser.clone(), about_pages.clone());
            // Each has its own thread, because an answer can take a while.
            thread::spawn(move || pass_on_question(stream, &questions.0, &questions.1));
        }
    });
    Ok(QuestionsFromAgents {
        about_the_browser: receiver,
        about_pages: receiver_about_pages,
    })
}

fn pass_on_question(
    mut stream: UnixStream,
    about_the_browser: &UnboundedSender<Question>,
    about_pages: &UnboundedSender<Question>,
) -> Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    let mut line = String::new();
    BufReader::new(&stream).read_line(&mut line)?;
    let answer = match serde_json::from_str(&line) {
        Ok(request) => {
            let questions = match Request::is_about_pages(&request) {
                true => about_pages,
                false => about_the_browser,
            };
            let (question, answer) = Question::new(request);
            questions.unbounded_send(question).ok();
            answer.recv().unwrap_or_else(|_| Answer {
                text: "The browser is closing.".into(),
                exit_code: COULD_NOT_TELL,
                picture: Vec::new(),
            })
        }
        Err(_) => Answer {
            text: "The browser that is open doesn't know this command. Restart it.".into(),
            exit_code: COULD_NOT_TELL,
            picture: Vec::new(),
        },
    };
    let mut bytes = serde_json::to_vec(&answer)?;
    bytes.push(b'\n');
    bytes.extend(answer.picture);
    stream.write_all(&bytes)?;
    Ok(())
}

/// Asks the browser that is open with this setup folder.
pub fn ask(setup_folder: &Path, request: &Request) -> Result<Answer> {
    ask_at(&find_socket(setup_folder)?, request, LONGEST_WAIT, true)
        .with_context(|| format!("setup folder {}", setup_folder.display()))
}

/// The same, quietly, waiting no longer than `longest_wait`.
pub fn ask_quietly(setup_folder: &Path, request: &Request, longest_wait: Duration) -> Result<Answer> {
    ask_at(&find_socket(setup_folder)?, request, longest_wait, false)
}

fn ask_at(
    socket: &Path,
    request: &Request,
    longest_wait: Duration,
    says_that_it_waits: bool,
) -> Result<Answer> {
    let mut stream = UnixStream::connect(socket).map_err(|error| match error.kind() {
        ErrorKind::NotFound | ErrorKind::ConnectionRefused => {
            anyhow::anyhow!("the browser isn't running, so nothing was checked in it")
        }
        _ => anyhow::anyhow!(
            "could not ask the browser, so nothing was checked in it: {error}. A sandbox may \
             be blocking {}",
            socket.display()
        ),
    })?;
    let mut line = serde_json::to_string(request)?;
    line.push('\n');
    stream.write_all(line.as_bytes())?;
    stream.shutdown(Shutdown::Write)?;

    stream.set_read_timeout(Some(TIME_BEFORE_SAYING_WE_WAIT.min(longest_wait)))?;
    let started = Instant::now();
    let mut has_said_we_wait = false;
    let mut answer = Vec::new();
    while let Err(error) = stream.read_to_end(&mut answer) {
        ensure!(
            matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut),
            "the browser stopped answering: {error}"
        );
        ensure!(
            started.elapsed() < longest_wait,
            "the browser didn't answer within {} seconds",
            longest_wait.as_secs()
        );
        if says_that_it_waits && !has_said_we_wait {
            has_said_we_wait = true;
            eprintln!("The browser is busy, perhaps with a mod that never finishes. Waiting…");
        }
    }
    ensure!(!answer.is_empty(), "the browser quit before it answered");
    // JSON never has a line break inside its text.
    let end_of_line = answer.iter().position(|byte| *byte == b'\n');
    let picture = answer.split_off(end_of_line.map_or(answer.len(), |end| end + 1));
    let answer = serde_json::from_slice(&answer)
        .context("the browser gave an answer that makes no sense")?;
    Ok(Answer { picture, ..answer })
}

/// The name comes from the folder's real path, so every way of writing the path
/// leads to the same browser. It isn't in the setup folder itself, because paths
/// of sockets must be short, and people share that folder.
fn find_socket(setup_folder: &Path) -> Result<PathBuf> {
    let real_path = fs::canonicalize(setup_folder)
        .or_else(|_| std::path::absolute(setup_folder))
        .context("could not find the setup folder")?;
    let parent = find_private_folder()?.join("describe-browser");
    match DirBuilder::new().mode(0o700).create(&parent) {
        Err(error) if error.kind() != ErrorKind::AlreadyExists => {
            return Err(error).with_context(|| format!("could not create {}", parent.display()));
        }
        _ => {}
    }
    let name = hash(real_path.as_os_str().as_bytes());
    Ok(parent.join(format!("{name:016x}.sock")))
}

/// A folder that macOS makes for each user, which others can't open. It is asked
/// for directly, because agents often change `TMPDIR`, and the temporary folder
/// is emptied every few days.
fn find_private_folder() -> Result<PathBuf> {
    let mut path = [0_u8; libc::PATH_MAX as usize];
    // SAFETY: The buffer is as long as we say, and is ours.
    let length = unsafe {
        libc::confstr(
            libc::_CS_DARWIN_USER_CACHE_DIR,
            path.as_mut_ptr().cast(),
            path.len(),
        )
    };
    ensure!(
        length > 0 && length <= path.len(),
        "macOS didn't say where private files go"
    );
    let path = CStr::from_bytes_until_nul(&path)?;
    Ok(PathBuf::from(OsStr::from_bytes(path.to_bytes())))
}

/// FNV-1a. Rust's own hashes may change between versions.
fn hash(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::temporary_folder::TemporaryFolder;
    use futures::{StreamExt, executor::block_on};

    #[test]
    fn a_question_reaches_the_browser_and_the_answer_comes_back() {
        let folder = TemporaryFolder::new();
        let socket = folder.path().join("s");
        let error = ask_at(&socket, &Request::ConfigProblems, LONGEST_WAIT, true).unwrap_err();
        assert!(error.to_string().contains("isn't running"), "{error}");

        let mut questions = listen_at(&socket).unwrap().about_the_browser;
        let mode = fs::metadata(&socket).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        let expected = Answer {
            text: "Two\nlines".into(),
            exit_code: 1,
            picture: b"a\nb\n\xff".into(),
        };
        let given = expected.clone();
        let browser = thread::spawn(move || {
            let question = block_on(questions.next()).unwrap();
            assert_eq!(question.request, Request::ConfigProblems);
            question.answer(given);
            // Then it quits while someone is asking.
            drop(block_on(questions.next()));
        });
        assert_eq!(ask_at(&socket, &Request::ConfigProblems, LONGEST_WAIT, true).unwrap(), expected);
        let answer = ask_at(&socket, &Request::ConfigProblems, LONGEST_WAIT, true).unwrap();
        assert_eq!(answer.exit_code, COULD_NOT_TELL);
        browser.join().unwrap();
    }

    #[test]
    fn questions_about_pages_have_their_own_line_and_do_not_wait_for_the_others() {
        let folder = TemporaryFolder::new();
        let socket = folder.path().join("s");
        let QuestionsFromAgents {
            about_the_browser,
            mut about_pages,
        } = listen_at(&socket).unwrap();
        // Nobody answers about the browser, as when a dialog is open there.
        let _waiting = about_the_browser;
        let browser = thread::spawn(move || {
            let question = block_on(about_pages.next()).unwrap();
            let secret = match &question.request {
                Request::ListTabs { secret } => secret.clone(),
                other => panic!("{other:?}"),
            };
            question.answer(Answer {
                text: format!("tabs for {secret}"),
                exit_code: 0,
                picture: Vec::new(),
            });
        });
        let request = Request::ListTabs {
            secret: "s3cret".into(),
        };
        let answer = ask_at(&socket, &request, Duration::from_secs(5), false).unwrap();
        assert_eq!(answer.text, "tabs for s3cret");
        browser.join().unwrap();
        let request = Request::ConfigProblems;
        let error = ask_at(&socket, &request, Duration::from_millis(300), false).unwrap_err();
        assert!(error.to_string().contains("didn't answer"), "{error}");
    }

    #[test]
    fn a_second_browser_leaves_the_first_one_its_questions() {
        let folder = TemporaryFolder::new();
        let socket = folder.path().join("s");
        // Left behind by one that has quit.
        drop(UnixListener::bind(&socket).unwrap());
        let error = ask_at(&socket, &Request::ConfigProblems, LONGEST_WAIT, true).unwrap_err();
        assert!(error.to_string().contains("isn't running"), "{error}");
        let _first = listen_at(&socket).unwrap();
        assert!(listen_at(&socket).is_err());
    }

    #[test]
    fn every_way_to_write_a_folder_leads_to_the_same_browser() {
        let folder = TemporaryFolder::new();
        folder.write("setup/file", "");
        folder.write("other/file", "");
        let setup = folder.path().join("setup");
        let link = folder.path().join("link");
        std::os::unix::fs::symlink(&setup, &link).unwrap();
        let socket = find_socket(&setup).unwrap();
        assert_eq!(find_socket(&link).unwrap(), socket);
        assert_eq!(find_socket(&setup.join("../setup/")).unwrap(), socket);
        assert_ne!(find_socket(&folder.path().join("other")).unwrap(), socket);
        // macOS allows no more than this.
        assert!(socket.as_os_str().len() < 104);
        let parent = fs::metadata(socket.parent().unwrap()).unwrap();
        assert_eq!(parent.permissions().mode() & 0o777, 0o700);
    }
}
