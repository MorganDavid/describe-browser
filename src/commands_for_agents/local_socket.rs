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
pub fn listen_for_questions(setup_folder: &Path) -> Result<UnboundedReceiver<Question>> {
    // Otherwise its real path isn't known yet.
    fs::create_dir_all(setup_folder)
        .with_context(|| format!("could not create {}", setup_folder.display()))?;
    listen_at(&find_socket(setup_folder)?)
}

fn listen_at(socket: &Path) -> Result<UnboundedReceiver<Question>> {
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
    let (questions, receiver) = unbounded();
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let questions = questions.clone();
            // Each has its own thread, because an answer can take a while.
            thread::spawn(move || pass_on_question(stream, &questions));
        }
    });
    Ok(receiver)
}

fn pass_on_question(mut stream: UnixStream, questions: &UnboundedSender<Question>) -> Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    let mut line = String::new();
    BufReader::new(&stream).read_line(&mut line)?;
    let answer = match serde_json::from_str(&line) {
        Ok(request) => {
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
    ask_at(&find_socket(setup_folder)?, request)
        .with_context(|| format!("setup folder {}", setup_folder.display()))
}

fn ask_at(socket: &Path, request: &Request) -> Result<Answer> {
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

    stream.set_read_timeout(Some(TIME_BEFORE_SAYING_WE_WAIT))?;
    let started = Instant::now();
    let mut has_said_we_wait = false;
    let mut answer = Vec::new();
    while let Err(error) = stream.read_to_end(&mut answer) {
        ensure!(
            matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut),
            "the browser stopped answering: {error}"
        );
        ensure!(
            started.elapsed() < LONGEST_WAIT,
            "the browser didn't answer within {} seconds",
            LONGEST_WAIT.as_secs()
        );
        if !has_said_we_wait {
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
        let error = ask_at(&socket, &Request::ConfigProblems).unwrap_err();
        assert!(error.to_string().contains("isn't running"), "{error}");

        let mut questions = listen_at(&socket).unwrap();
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
        assert_eq!(ask_at(&socket, &Request::ConfigProblems).unwrap(), expected);
        let answer = ask_at(&socket, &Request::ConfigProblems).unwrap();
        assert_eq!(answer.exit_code, COULD_NOT_TELL);
        browser.join().unwrap();
    }

    #[test]
    fn a_second_browser_leaves_the_first_one_its_questions() {
        let folder = TemporaryFolder::new();
        let socket = folder.path().join("s");
        // Left behind by one that has quit.
        drop(UnixListener::bind(&socket).unwrap());
        let error = ask_at(&socket, &Request::ConfigProblems).unwrap_err();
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
