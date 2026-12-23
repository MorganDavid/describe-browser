//! Starts programs as the commands of site mods: without a shell, so each argument arrives as
//! it is, in your home folder, with the environment of your login shell, and no input. It keeps
//! the start of what they print, and stops them when they take too long.

use super::{FinishedProgram, ProgramsOnThisMac};
use futures::{FutureExt as _, channel::oneshot, future::LocalBoxFuture};
use std::{
    ffi::OsString,
    io::Read,
    os::unix::{fs::PermissionsExt as _, process::CommandExt as _},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex, OnceLock},
    thread,
    time::{Duration, Instant},
};

/// How long a program may run, and how much of what it prints is kept.
#[derive(Clone, Copy, Debug)]
pub struct LimitsOfPrograms {
    pub longest_run: Duration,
    /// Of stdout, and of stderr. The rest is read and dropped.
    pub most_bytes: usize,
}

pub const LIMITS_OF_COMMANDS: LimitsOfPrograms = LimitsOfPrograms {
    longest_run: Duration::from_secs(10),
    most_bytes: 1024 * 1024,
};

/// How long the output is still read after the program ended. A program it started may keep it
/// open, and then what came until here is enough.
const LONGEST_WAIT_FOR_THE_REST_OF_THE_OUTPUT: Duration = Duration::from_secs(1);
/// What is printed before the environment, so that what your shell's files print comes before.
const MARK_BEFORE_THE_ENVIRONMENT: &str = "describe-browser-environment";

/// Without a shell. The environment of the login shell is read once, the first time it is needed.
pub struct ProgramsStartedWithoutAShell {
    login_shell: PathBuf,
    home_folder: PathBuf,
    limits: LimitsOfPrograms,
    environment: Arc<OnceLock<Vec<(OsString, OsString)>>>,
}

impl ProgramsStartedWithoutAShell {
    pub fn new(login_shell: PathBuf, home_folder: PathBuf, limits: LimitsOfPrograms) -> Self {
        Self {
            login_shell,
            home_folder,
            limits,
            environment: Arc::default(),
        }
    }

    /// On a thread of its own, because it waits for the program.
    fn on_a_thread<Answer: Send + 'static>(
        &self,
        work: impl FnOnce(&[(OsString, OsString)], &Path, LimitsOfPrograms) -> Answer + Send + 'static,
    ) -> LocalBoxFuture<'static, Option<Answer>> {
        let (sender, answer) = oneshot::channel();
        let (shell, home, limits) = (self.login_shell.clone(), self.home_folder.clone(), self.limits);
        let environment = self.environment.clone();
        thread::spawn(move || {
            let environment =
                environment.get_or_init(|| read_environment_of_login_shell(&shell, &home, limits));
            sender.send(work(environment, &home, limits)).ok();
        });
        answer.map(Result::ok).boxed_local()
    }
}

impl ProgramsOnThisMac for ProgramsStartedWithoutAShell {
    fn find_program(&self, program: &str) -> LocalBoxFuture<'static, Result<PathBuf, String>> {
        let program = program.to_string();
        let found = self.on_a_thread(move |environment, _, _| {
            let path = environment.iter().find(|(name, _)| name == "PATH");
            let path = path.map(|(_, path)| path.clone()).unwrap_or_default();
            find_program_in(&program, &path)
        });
        found.map(|found| found.unwrap_or_else(|| Err("Describe is closing".into()))).boxed_local()
    }

    fn run_program(
        &self,
        program: &Path,
        arguments: Vec<String>,
    ) -> LocalBoxFuture<'static, Result<FinishedProgram, String>> {
        let program = program.to_path_buf();
        let finished = self.on_a_thread(move |environment, home, limits| {
            run_without_a_shell(&program, &arguments, environment, home, limits)
        });
        let closing = || Err("Describe is closing".to_string());
        finished.map(move |finished| finished.unwrap_or_else(closing)).boxed_local()
    }
}

/// A whole path as it is, if a program is there. A name in the folders of `path`, the first
/// that has it.
fn find_program_in(program: &str, path: &std::ffi::OsStr) -> Result<PathBuf, String> {
    let is_program = |file: &Path| {
        file.metadata()
            .is_ok_and(|about| about.is_file() && about.permissions().mode() & 0o111 != 0)
    };
    if program.starts_with('/') {
        let file = PathBuf::from(program);
        return match is_program(&file) {
            true => Ok(file),
            false => Err(format!("there is no program at {program}")),
        };
    }
    if program.is_empty() || program.contains('/') {
        return Err("a program is a name, such as zed, or a whole path".into());
    }
    std::env::split_paths(path)
        .map(|folder| folder.join(program))
        .find(|file| file.is_absolute() && is_program(file))
        .ok_or_else(|| format!("there is no program called {program} in the PATH of your login shell"))
}

/// As your shell has it after it read its files. Without that, what the browser has.
fn read_environment_of_login_shell(
    shell: &Path,
    home: &Path,
    limits: LimitsOfPrograms,
) -> Vec<(OsString, OsString)> {
    // The shell finds its files in the home folder.
    let own = std::env::vars_os().filter(|(name, _)| name != "HOME");
    let mut own: Vec<_> = own.collect();
    own.push(("HOME".into(), home.into()));
    let print = format!("printf '{MARK_BEFORE_THE_ENVIRONMENT}\\0'; /usr/bin/env -0");
    let arguments = ["-l".to_string(), "-c".to_string(), print];
    let read = run_and_keep_bytes(shell, &arguments, &own, home, limits);
    let stdout = match read {
        Ok((Some(0), stdout, _)) => stdout,
        _ => {
            tracing::warn!("commands of site mods: couldn't read the environment of {}", shell.display());
            return own;
        }
    };
    let mark = format!("{MARK_BEFORE_THE_ENVIRONMENT}\0");
    let Some(start) = find_bytes(&stdout, mark.as_bytes()) else {
        return own;
    };
    let environment = stdout[start + mark.len()..].split(|byte| *byte == 0);
    let environment = environment.filter_map(|entry| {
        let equals = entry.iter().position(|byte| *byte == b'=')?;
        let text = |bytes: &[u8]| OsString::from(String::from_utf8_lossy(bytes).into_owned());
        Some((text(&entry[..equals]), text(&entry[equals + 1..])))
    });
    environment.collect()
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|window| window == needle)
}

fn run_without_a_shell(
    program: &Path,
    arguments: &[String],
    environment: &[(OsString, OsString)],
    home: &Path,
    limits: LimitsOfPrograms,
) -> Result<FinishedProgram, String> {
    let (exit_code, stdout, stderr) = run_and_keep_bytes(program, arguments, environment, home, limits)?;
    Ok(FinishedProgram {
        exit_code,
        stdout: String::from_utf8_lossy(&stdout).into_owned(),
        stderr: String::from_utf8_lossy(&stderr).into_owned(),
    })
}

type KeptBytes = Arc<Mutex<Vec<u8>>>;

/// The exit code, `None` if a signal ended it, and the start of stdout and stderr.
fn run_and_keep_bytes(
    program: &Path,
    arguments: &[String],
    environment: &[(OsString, OsString)],
    home: &Path,
    limits: LimitsOfPrograms,
) -> Result<(Option<i32>, Vec<u8>, Vec<u8>), String> {
    let started = Instant::now();
    let mut child = Command::new(program)
        .args(arguments)
        .env_clear()
        .envs(environment.iter().map(|(name, value)| (name, value)))
        .current_dir(home)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        // Its own group, so that what it starts is stopped with it.
        .process_group(0)
        .spawn()
        .map_err(|error| format!("{} couldn't start: {error}", program.display()))?;
    let (stdout, stdout_read) = keep_reading(child.stdout.take(), limits.most_bytes);
    let (stderr, stderr_read) = keep_reading(child.stderr.take(), limits.most_bytes);
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() < limits.longest_run => thread::sleep(Duration::from_millis(5)),
            Ok(None) | Err(_) => {
                stop_with_what_it_started(&mut child);
                return Err(format!("it was stopped after {} seconds", limits.longest_run.as_secs()));
            }
        }
    };
    let ended = Instant::now();
    for read in [stdout_read, stderr_read] {
        let left = LONGEST_WAIT_FOR_THE_REST_OF_THE_OUTPUT.saturating_sub(ended.elapsed());
        read.recv_timeout(left).ok();
    }
    let take = |kept: KeptBytes| std::mem::take(&mut *kept.lock().unwrap_or_else(|it| it.into_inner()));
    Ok((status.code(), take(stdout), take(stderr)))
}

/// Keeps the first `most_bytes`, and reads the rest so that the program never waits for room.
/// The receiver hears when the pipe has closed.
fn keep_reading(
    pipe: Option<impl Read + Send + 'static>,
    most_bytes: usize,
) -> (KeptBytes, std::sync::mpsc::Receiver<()>) {
    let kept = KeptBytes::default();
    let (done, has_closed) = std::sync::mpsc::channel();
    let keeping = kept.clone();
    thread::spawn(move || {
        if let Some(mut pipe) = pipe {
            let mut buffer = [0; 64 * 1024];
            while let Ok(count @ 1..) = pipe.read(&mut buffer) {
                let mut kept = keeping.lock().unwrap_or_else(|it| it.into_inner());
                let room = most_bytes.saturating_sub(kept.len());
                kept.extend_from_slice(&buffer[..count.min(room)]);
            }
        }
        done.send(()).ok();
    });
    (kept, has_closed)
}

fn stop_with_what_it_started(child: &mut Child) {
    if let Ok(group) = libc::pid_t::try_from(child.id()) {
        // SAFETY: Only sends a signal, to the group that this child leads.
        unsafe { libc::kill(-group, libc::SIGKILL) };
    }
    child.kill().ok();
    child.wait().ok();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::temporary_folder::TemporaryFolder;

    const SMALL: LimitsOfPrograms = LimitsOfPrograms {
        longest_run: Duration::from_millis(500),
        most_bytes: 1000,
    };

    fn run(program: &str, arguments: &[&str], limits: LimitsOfPrograms) -> Result<FinishedProgram, String> {
        run_in(&TemporaryFolder::new(), program, arguments, limits)
    }

    fn run_in(
        folder: &TemporaryFolder,
        program: &str,
        arguments: &[&str],
        limits: LimitsOfPrograms,
    ) -> Result<FinishedProgram, String> {
        let environment = [("PATH".into(), "/usr/bin:/bin".into())];
        let arguments: Vec<_> = arguments.iter().map(|it| it.to_string()).collect();
        run_without_a_shell(Path::new(program), &arguments, &environment, folder.path(), limits)
    }

    #[test]
    fn each_argument_arrives_as_it_is_without_a_shell() {
        let tricks = ["; rm -rf ~", "$(touch /tmp/never)", "a 'b' \"c\"", "`id`", "&& echo &", "*"];
        let mut arguments = vec!["%s\\n"];
        arguments.extend(tricks);
        let finished = run("/usr/bin/printf", &arguments, LIMITS_OF_COMMANDS).unwrap();
        assert_eq!(finished.exit_code, Some(0));
        assert_eq!(finished.stdout, tricks.map(|it| format!("{it}\n")).concat());
        assert_eq!(finished.stderr, "");
    }

    #[test]
    fn it_runs_in_the_home_folder_with_only_the_environment_it_is_given() {
        let folder = TemporaryFolder::new();
        let script = "pwd -P; echo \"$PATH\"; echo \"$HOME\"; exit 3";
        let finished = run_in(&folder, "/bin/sh", &["-c", script], LIMITS_OF_COMMANDS).unwrap();
        let lines: Vec<_> = finished.stdout.lines().collect();
        let home = folder.path().canonicalize().unwrap();
        assert_eq!(lines[0], home.to_str().unwrap());
        assert_eq!(lines[1..], ["/usr/bin:/bin", ""]);
        assert_eq!(finished.exit_code, Some(3));
    }

    #[test]
    fn output_over_the_limit_is_cut_and_the_rest_is_read() {
        // Far more than a pipe holds, on both, so a program that isn't read would wait forever.
        let script = "head -c 300000 /dev/zero | tr '\\0' a; head -c 300000 /dev/zero | tr '\\0' b >&2";
        let finished = run("/bin/sh", &["-c", script], SMALL).unwrap();
        assert_eq!(finished.exit_code, Some(0));
        assert_eq!(finished.stdout, "a".repeat(1000));
        assert_eq!(finished.stderr, "b".repeat(1000));
        let only_stderr = "head -c 300000 /dev/zero >&2; echo done";
        let finished = run("/bin/sh", &["-c", only_stderr], SMALL).unwrap();
        assert_eq!(finished.stdout, "done\n");
        assert_eq!(finished.stderr.len(), 1000);
    }

    #[test]
    fn a_program_that_takes_too_long_is_stopped_with_what_it_started() {
        let began = Instant::now();
        let error = run("/bin/sh", &["-c", "sleep 30 & sleep 30"], SMALL).unwrap_err();
        assert!(error.contains("stopped after"), "{error}");
        assert!(began.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn what_it_prints_that_is_not_text_is_replaced() {
        let finished = run("/usr/bin/printf", &["a\\377b"], LIMITS_OF_COMMANDS).unwrap();
        assert_eq!(finished.stdout, "a\u{fffd}b");
    }

    #[test]
    fn a_program_is_found_by_its_whole_path_or_in_the_path() {
        let path = std::ffi::OsStr::new("/nowhere:/usr/bin:/bin");
        assert_eq!(find_program_in("touch", path).unwrap(), Path::new("/usr/bin/touch"));
        assert_eq!(find_program_in("/bin/echo", path).unwrap(), Path::new("/bin/echo"));
        assert!(find_program_in("/bin/not-a-program", path).unwrap_err().contains("no program at"));
        assert!(find_program_in("not-a-program", path).unwrap_err().contains("PATH of your login shell"));
        assert!(find_program_in("bin/echo", path).is_err());
        // A folder isn't a program.
        assert!(find_program_in("/bin", path).is_err());
    }

    #[test]
    fn the_environment_is_what_the_login_shell_has() {
        let folder = TemporaryFolder::new();
        folder.write(".profile", "echo hello from the profile\nexport FROM_THE_PROFILE='a b'\n");
        // sh reads $HOME/.profile as a login shell.
        let environment = read_environment_of_login_shell(Path::new("/bin/sh"), folder.path(), LIMITS_OF_COMMANDS);
        let value = environment.iter().find(|(name, _)| name == "FROM_THE_PROFILE");
        assert_eq!(value.map(|(_, value)| value.to_str().unwrap()), Some("a b"));
        let home = environment.iter().find(|(name, _)| name == "HOME");
        assert_eq!(home.map(|(_, home)| PathBuf::from(home)), Some(folder.path().to_path_buf()));
    }
}
