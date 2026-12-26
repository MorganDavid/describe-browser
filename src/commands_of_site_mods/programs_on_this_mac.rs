//! Starts programs as the commands of site mods: without a shell, so each argument arrives as
//! it is, in your home folder, with the environment of your login shell, and no input. It keeps
//! the start of what they print, and stops them when they take too long, or when the browser
//! quits.

use super::{FinishedProgram, FoundProgram, PROGRAM_CHANGED, ProgramsOnThisMac};
use crate::permissions::IdentityOfProgramFile;
use futures::{FutureExt as _, channel::oneshot, future::LocalBoxFuture};
use std::{
    collections::BTreeSet,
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
    running: GroupsOfRunningPrograms,
}

/// The process group of each program that runs now, which it leads. Changed only while it is
/// locked, and a group leaves it before its program is reaped, so a signal never reaches
/// another program that got the same number.
#[derive(Clone, Default)]
struct GroupsOfRunningPrograms(Arc<Mutex<BTreeSet<libc::pid_t>>>);

impl GroupsOfRunningPrograms {
    fn lock(&self) -> std::sync::MutexGuard<'_, BTreeSet<libc::pid_t>> {
        self.0.lock().unwrap_or_else(|it| it.into_inner())
    }

    fn stop_every_one(&self) {
        let running = self.lock();
        for group in running.iter() {
            // SAFETY: Only sends a signal, to a group that a program of ours leads and that
            // wasn't reaped, since it is still in the set that we hold.
            unsafe { libc::kill(-group, libc::SIGKILL) };
        }
    }
}

impl ProgramsStartedWithoutAShell {
    pub fn new(login_shell: PathBuf, home_folder: PathBuf, limits: LimitsOfPrograms) -> Self {
        Self {
            login_shell,
            home_folder,
            limits,
            environment: Arc::default(),
            running: GroupsOfRunningPrograms::default(),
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
    fn find_program(&self, program: &str) -> LocalBoxFuture<'static, Result<FoundProgram, String>> {
        let program = program.to_string();
        let found = self.on_a_thread(move |environment, _, _| {
            let path = environment.iter().find(|(name, _)| name == "PATH");
            let path = path.map(|(_, path)| path.clone()).unwrap_or_default();
            find_program_in(&program, &path).and_then(|found| follow_to_the_program_file(&found))
        });
        found.map(|found| found.unwrap_or_else(|| Err("Describe is closing".into()))).boxed_local()
    }

    fn run_program(
        &self,
        program: &FoundProgram,
        arguments: Vec<String>,
    ) -> LocalBoxFuture<'static, Result<FinishedProgram, String>> {
        let program = program.clone();
        let running = self.running.clone();
        let finished = self.on_a_thread(move |environment, home, limits| {
            if read_identity_of_program_file(&program.path).as_ref() != Ok(&program.identity) {
                return Err(PROGRAM_CHANGED.to_string());
            }
            run_without_a_shell(&program.path, &arguments, environment, home, limits, &running)
        });
        let closing = || Err("Describe is closing".to_string());
        finished.map(move |finished| finished.unwrap_or_else(closing)).boxed_local()
    }

    fn stop_every_running_program(&self) {
        self.running.stop_every_one();
    }
}

/// The program's own file, after every link, and which file it is now. The dialog shows this
/// path, so a link named `zed` that leads to `/bin/bash` shows `/bin/bash`.
fn follow_to_the_program_file(found: &Path) -> Result<FoundProgram, String> {
    let path = found
        .canonicalize()
        .map_err(|error| format!("{} can't be followed to its file: {error}", found.display()))?;
    let identity = read_identity_of_program_file(&path)?;
    Ok(FoundProgram { path, identity })
}

/// Of the file itself: a link that was put at its path since is another file.
fn read_identity_of_program_file(path: &Path) -> Result<IdentityOfProgramFile, String> {
    let metadata = std::fs::symlink_metadata(path)
        .map_err(|error| format!("{} can't be read: {error}", path.display()))?;
    Ok(IdentityOfProgramFile::read_from_metadata(&metadata))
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
        .ok_or_else(|| {
            format!(
                "there is no program called {program} in the PATH of your login shell. A PATH set only in ~/.zshrc isn't read: set it in ~/.zprofile or ~/.zshenv, or name the program by its whole path"
            )
        })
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
    let read = run_and_keep_bytes(shell, &arguments, &own, home, limits, None);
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
    running: &GroupsOfRunningPrograms,
) -> Result<FinishedProgram, String> {
    let (exit_code, mut stdout, mut stderr) =
        run_and_keep_bytes(program, arguments, environment, home, limits, Some(running))?;
    for output in [&mut stdout, &mut stderr] {
        if output.len() >= limits.most_bytes {
            cut_at_the_last_whole_character(output);
        }
    }
    Ok(FinishedProgram {
        exit_code,
        stdout: String::from_utf8_lossy(&stdout).into_owned(),
        stderr: String::from_utf8_lossy(&stderr).into_owned(),
    })
}

/// Drops a character of UTF-8 that the limit cut in two, so the text doesn't end in `�`.
fn cut_at_the_last_whole_character(bytes: &mut Vec<u8>) {
    let is_continuation = |byte: u8| byte & 0b1100_0000 == 0b1000_0000;
    let last_four = bytes.len().saturating_sub(4);
    let Some(start) = (last_four..bytes.len()).rev().find(|place| !is_continuation(bytes[*place])) else {
        return;
    };
    let length_of_character = match bytes[start] {
        0xc0..=0xdf => 2,
        0xe0..=0xef => 3,
        0xf0..=0xf7 => 4,
        _ => 1,
    };
    if bytes.len() - start < length_of_character {
        bytes.truncate(start);
    }
}

type KeptBytes = Arc<Mutex<Vec<u8>>>;

/// The exit code, `None` if a signal ended it, and the start of stdout and stderr. While it
/// runs, its group is in `running`, if there is one.
fn run_and_keep_bytes(
    program: &Path,
    arguments: &[String],
    environment: &[(OsString, OsString)],
    home: &Path,
    limits: LimitsOfPrograms,
    running: Option<&GroupsOfRunningPrograms>,
) -> Result<(Option<i32>, Vec<u8>, Vec<u8>), String> {
    let started = Instant::now();
    let held = running.map(GroupsOfRunningPrograms::lock);
    let spawned = Command::new(program)
        .args(arguments)
        .env_clear()
        .envs(environment.iter().map(|(name, value)| (name, value)))
        .current_dir(home)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        // Its own group, so that what it starts is stopped with it.
        .process_group(0)
        .spawn();
    let group = spawned.as_ref().ok().and_then(|child| libc::pid_t::try_from(child.id()).ok());
    if let (Some(mut held), Some(group)) = (held, group) {
        held.insert(group);
    }
    let mut child = spawned.map_err(|error| format!("{} couldn't start: {error}", program.display()))?;
    let (stdout, stdout_read) = keep_reading(child.stdout.take(), limits.most_bytes);
    let (stderr, stderr_read) = keep_reading(child.stderr.take(), limits.most_bytes);
    // Reaped only while the set is locked, after its group left it.
    let try_wait = |child: &mut Child| {
        let mut held = running.map(GroupsOfRunningPrograms::lock);
        let status = child.try_wait();
        if matches!(status, Ok(Some(_)))
            && let (Some(held), Some(group)) = (held.as_mut(), group)
        {
            held.remove(&group);
        }
        status
    };
    let status = loop {
        match try_wait(&mut child) {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() < limits.longest_run => thread::sleep(Duration::from_millis(5)),
            Ok(None) | Err(_) => {
                let held = running.map(GroupsOfRunningPrograms::lock);
                stop_with_what_it_started(&mut child);
                if let (Some(mut held), Some(group)) = (held, group) {
                    held.remove(&group);
                }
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
        let running = GroupsOfRunningPrograms::default();
        run_without_a_shell(Path::new(program), &arguments, &environment, folder.path(), limits, &running)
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
        let error = find_program_in("not-a-program", path).unwrap_err();
        assert!(error.contains("PATH of your login shell") && error.contains("~/.zprofile"), "{error}");
        assert!(find_program_in("bin/echo", path).is_err());
        // A folder isn't a program.
        assert!(find_program_in("/bin", path).is_err());
    }

    #[test]
    fn a_link_is_followed_to_the_program_file_so_a_link_to_bash_is_bash() {
        let folder = TemporaryFolder::new();
        let bin = folder.path().join("bin");
        std::fs::create_dir(&bin).unwrap();
        std::os::unix::fs::symlink("/bin/bash", bin.join("zed")).unwrap();
        let found = follow_to_the_program_file(&find_program_in("zed", bin.as_os_str()).unwrap()).unwrap();
        assert_eq!(found.path, Path::new("/bin/bash"));
        assert_eq!(found.identity, read_identity_of_program_file(Path::new("/bin/bash")).unwrap());
        // Swapped to lead elsewhere: another file, which the user wasn't asked about.
        std::fs::remove_file(bin.join("zed")).unwrap();
        std::os::unix::fs::symlink("/bin/echo", bin.join("zed")).unwrap();
        let swapped = follow_to_the_program_file(&bin.join("zed")).unwrap();
        assert_eq!(swapped.path, Path::new("/bin/echo"));
        assert_ne!(swapped.identity, found.identity);
    }

    #[test]
    fn a_program_file_that_was_replaced_since_it_was_found_does_not_run() {
        let folder = TemporaryFolder::new();
        folder.write("tool", "#!/bin/sh\necho first\n");
        let tool = folder.path().join("tool");
        std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
        let programs = ProgramsStartedWithoutAShell::new("/bin/sh".into(), folder.path().into(), SMALL);
        let found = futures::executor::block_on(programs.find_program(tool.to_str().unwrap())).unwrap();
        assert_eq!(found.path, tool.canonicalize().unwrap());
        let finished = futures::executor::block_on(programs.run_program(&found, vec![])).unwrap();
        assert_eq!(finished.stdout, "first\n");
        // Another file at the same path.
        std::fs::remove_file(&tool).unwrap();
        folder.write("tool", "#!/bin/sh\necho second, much longer\n");
        std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
        let error = futures::executor::block_on(programs.run_program(&found, vec![])).unwrap_err();
        assert_eq!(error, PROGRAM_CHANGED);
        let found_again = futures::executor::block_on(programs.find_program(tool.to_str().unwrap())).unwrap();
        assert_ne!(found_again.identity, found.identity);
    }

    #[test]
    fn quitting_stops_every_program_that_still_runs() {
        let limits = LimitsOfPrograms { longest_run: Duration::from_secs(30), most_bytes: 1000 };
        let programs = ProgramsStartedWithoutAShell::new("/bin/sh".into(), std::env::temp_dir(), limits);
        let found = futures::executor::block_on(programs.find_program("/bin/sleep")).unwrap();
        let began = Instant::now();
        let running = programs.run_program(&found, vec!["30".into()]);
        while programs.running.lock().is_empty() {
            assert!(began.elapsed() < Duration::from_secs(5), "it never started");
            thread::sleep(Duration::from_millis(5));
        }
        programs.stop_every_running_program();
        let finished = futures::executor::block_on(running).unwrap();
        assert_eq!(finished.exit_code, None, "a signal ended it");
        assert!(began.elapsed() < Duration::from_secs(5));
        assert!(programs.running.lock().is_empty());
    }

    #[test]
    fn output_is_cut_after_its_last_whole_character() {
        // 999 bytes, then the first byte of é, which takes 2.
        let script = "head -c 999 /dev/zero | tr '\\0' a; printf '\\303\\251'";
        let finished = run("/bin/sh", &["-c", script], SMALL).unwrap();
        assert_eq!(finished.stdout, "a".repeat(999));
        let mut whole = "aé".as_bytes().to_vec();
        cut_at_the_last_whole_character(&mut whole);
        assert_eq!(whole, "aé".as_bytes());
        let mut four = "a😀".as_bytes()[..4].to_vec();
        cut_at_the_last_whole_character(&mut four);
        assert_eq!(four, b"a");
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
