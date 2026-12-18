//! Keeps what the browser says, and what happened when it crashed, in
//! `~/Library/Logs/change-browse/`, where Console also finds them. Someone with a problem
//! can attach them to an issue, so they never hold whole addresses: only the website's host.
//!
//! - `browser.log`: everything that goes to the terminal, with the time. At most
//!   [`LARGEST_LOG`], then it becomes `browser.1.log`, and the one before `browser.2.log`.
//! - `crash-<time>.txt`: written when the browser panics. In a release build the panic then
//!   becomes a crash, so macOS writes its own report too, in `~/Library/Logs/DiagnosticReports/`.
//!
//! It owns this folder. Nothing else writes in it.

use std::{
    ffi::CStr,
    fs::{self, File, OpenOptions},
    io::{self, BufRead, BufReader, Write},
    os::fd::FromRawFd,
    panic::PanicHookInfo,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, OnceLock},
    thread,
    time::{Duration, Instant, SystemTime},
};

const LARGEST_LOG: u64 = 5 * 1024 * 1024;
const LOG: &str = "browser.log";
/// The older logs, newest first.
const OLDER_LOGS: [&str; 2] = ["browser.1.log", "browser.2.log"];
/// Its time of change is when the browser last started.
const LAST_START: &str = "last-start";
/// How long the browser waits, when it quits, for the last lines to reach the log.
const LONGEST_WAIT_FOR_LAST_LINES: Duration = Duration::from_millis(300);

/// Where the logs are, from `HOME`.
pub fn find_log_folder() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(Path::new(&home).join("Library/Logs/change-browse"))
}

/// What logging found when it started.
pub struct StartedLogging {
    /// A sentence for the window, if the browser crashed since it last started.
    pub notice_about_crash: Option<String>,
}

/// Call this once, first, before the browser starts. From then on, what goes to the
/// terminal also goes to the log, and a panic writes a crash report. If the folder can't be
/// made, the browser runs without them.
pub fn start_logging(folder: &Path) -> io::Result<StartedLogging> {
    fs::create_dir_all(folder)?;
    let crash = find_crash_since_last_start(folder);
    File::create(folder.join(LAST_START))?;
    let log = Arc::new(Mutex::new(LogFile::open(folder)?));
    let about_this_run = describe_this_run();
    log.lock()
        .unwrap()
        .write_line(&format!("Started. {about_this_run}"));
    write_crash_reports(folder.into(), log.clone(), about_this_run);
    // If this fails, the log has only what the browser says itself, such as crashes.
    if let Err(error) = send_terminal_also_to(log) {
        eprintln!("could not write what the browser says to its log: {error}");
    }
    Ok(StartedLogging {
        notice_about_crash: crash.map(|report| {
            format!(
                "change-browse quit unexpectedly last time. The report is in {}. Please attach \
                 it, and browser.log beside it, if you tell us about the problem.",
                report.display()
            )
        }),
    })
}

/// The newest report that was written after the last start.
fn find_crash_since_last_start(folder: &Path) -> Option<PathBuf> {
    let changed = |file: &Path| fs::metadata(file).and_then(|data| data.modified()).ok();
    let last_start = changed(&folder.join(LAST_START)).unwrap_or(SystemTime::UNIX_EPOCH);
    let reports = fs::read_dir(folder).ok()?.filter_map(|entry| {
        let file = entry.ok()?.path();
        let name = file.file_name()?.to_str()?;
        let is_report = name.starts_with("crash-") && name.ends_with(".txt");
        let when = changed(&file)?;
        (is_report && when >= last_start).then_some((when, file))
    });
    Some(reports.max()?.1)
}

/// The version of the browser and of macOS.
fn describe_this_run() -> String {
    let macos = objc2_foundation::NSProcessInfo::processInfo().operatingSystemVersionString();
    format!("change-browse {}, macOS {macos}", env!("CARGO_PKG_VERSION"))
}

/// The log file that is being written, which turns over when it is full.
struct LogFile {
    folder: PathBuf,
    file: File,
    size: u64,
}

impl LogFile {
    fn open(folder: &Path) -> io::Result<Self> {
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(folder.join(LOG))?;
        let size = file.metadata()?.len();
        Ok(Self {
            folder: folder.into(),
            file,
            size,
        })
    }

    /// With the time first, and without addresses.
    fn write_line(&mut self, line: &str) {
        let line = format!(
            "{} {}\n",
            format_time(c"%Y-%m-%d %H:%M:%S"),
            cut_addresses(line)
        );
        if self.size + line.len() as u64 > LARGEST_LOG {
            self.turn_over().ok();
        }
        // There is nowhere to say that the log can't be written.
        if self.file.write_all(line.as_bytes()).is_ok() {
            self.size += line.len() as u64;
        }
    }

    fn turn_over(&mut self) -> io::Result<()> {
        let names = [LOG]
            .iter()
            .chain(&OLDER_LOGS)
            .map(|name| self.folder.join(name));
        let files: Vec<_> = names.collect();
        for pair in files.windows(2).rev() {
            if pair[0].exists() {
                fs::rename(&pair[0], &pair[1])?;
            }
        }
        *self = Self::open(&self.folder)?;
        Ok(())
    }
}

/// Puts a pipe where the terminal was, and copies what comes through it to both.
fn send_terminal_also_to(log: Arc<Mutex<LogFile>>) -> io::Result<()> {
    let mut ends = [0; 2];
    // SAFETY: These only make and move file descriptors, which nothing else uses yet.
    let terminal = unsafe {
        let terminal = libc::dup(libc::STDERR_FILENO);
        if terminal < 0 || libc::pipe(ends.as_mut_ptr()) != 0 {
            return Err(io::Error::last_os_error());
        }
        libc::dup2(ends[1], libc::STDERR_FILENO);
        libc::close(ends[1]);
        terminal
    };
    TERMINAL_AND_PIPE.set((terminal, ends[0])).ok();
    // SAFETY: Both are open, and only these files close them.
    let (mut copy_of_terminal, pipe) =
        unsafe { (File::from_raw_fd(terminal), File::from_raw_fd(ends[0])) };
    thread::Builder::new().name("log".into()).spawn(move || {
        for line in BufReader::new(pipe).split(b'\n') {
            let Ok(mut line) = line else { break };
            line.push(b'\n');
            // Not if nobody reads it anymore, such as after a restart.
            copy_of_terminal.write_all(&line).ok();
            let text = String::from_utf8_lossy(&line);
            log.lock().unwrap().write_line(text.trim_end());
        }
    })?;
    // SAFETY: The function has the type that `atexit` wants.
    unsafe { libc::atexit(wait_for_last_lines) };
    Ok(())
}

/// The terminal as it was, and the end of the pipe that the log reads.
static TERMINAL_AND_PIPE: OnceLock<(i32, i32)> = OnceLock::new();

/// When the browser quits, so that what it said last is in the log. The process that
/// opens the browser again after a restart may keep the pipe open, so this can't wait for
/// its end.
extern "C" fn wait_for_last_lines() {
    let Some(&(terminal, pipe)) = TERMINAL_AND_PIPE.get() else {
        return;
    };
    let began = Instant::now();
    loop {
        let mut waiting: libc::c_int = 0;
        // SAFETY: FIONREAD writes one int.
        let asked = unsafe { libc::ioctl(pipe, libc::FIONREAD, &mut waiting) };
        if asked != 0 || waiting == 0 || began.elapsed() > LONGEST_WAIT_FOR_LAST_LINES {
            break;
        }
        thread::sleep(Duration::from_millis(5));
    }
    // What the end of the program says goes straight to the terminal.
    // SAFETY: Both are file descriptors.
    unsafe { libc::dup2(terminal, libc::STDERR_FILENO) };
}

/// Before macOS does, a panic writes a report of its own.
fn write_crash_reports(folder: PathBuf, log: Arc<Mutex<LogFile>>, about_this_run: String) {
    let print_as_usual = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        let report = describe_crash(panic, &about_this_run);
        let file = folder.join(format!("crash-{}.txt", format_time(c"%Y-%m-%d-%H%M%S")));
        let written = fs::write(&file, &report);
        // Not while the log is being written, which is where a panic may be.
        if let Ok(mut log) = log.try_lock() {
            let first_line = report.lines().next().unwrap_or_default();
            log.write_line(first_line);
            if written.is_ok() {
                log.write_line(&format!("The report is in {}", file.display()));
            }
        }
        print_as_usual(panic);
    }));
}

fn describe_crash(panic: &PanicHookInfo, about_this_run: &str) -> String {
    let message = panic
        .payload()
        .downcast_ref::<&str>()
        .map(|message| message.to_string())
        .or_else(|| panic.payload().downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "(no message)".into());
    let place = panic
        .location()
        .map(|place| format!("{}:{}", place.file(), place.line()))
        .unwrap_or_default();
    let thread = thread::current();
    let thread = thread.name().unwrap_or("(no name)");
    let backtrace = std::backtrace::Backtrace::force_capture();
    let report = format!(
        "change-browse crashed: {message}\nAt: {place}\nThread: {thread}\nWhen: {}\nRunning: \
         {about_this_run}\n\nBacktrace:\n{backtrace}\n",
        format_time(c"%Y-%m-%d %H:%M:%S %z")
    );
    cut_addresses(&report)
}

/// The local time, in the format of `strftime`.
fn format_time(format: &CStr) -> String {
    let mut buffer = [0u8; 64];
    // SAFETY: `localtime_r` fills the struct, and `strftime` writes at most `buffer.len()`.
    let written = unsafe {
        let now = libc::time(std::ptr::null_mut());
        let mut parts = std::mem::zeroed();
        libc::localtime_r(&now, &mut parts);
        libc::strftime(
            buffer.as_mut_ptr().cast(),
            buffer.len(),
            format.as_ptr(),
            &parts,
        )
    };
    String::from_utf8_lossy(&buffer[..written]).into()
}

/// Leaves only the website of each address, such as `https://example.com/…`. A `data:`
/// address is the page itself, so none of it stays.
fn cut_addresses(text: &str) -> String {
    const KEEP_HOST: [&str; 4] = ["https://", "http://", "wss://", "ws://"];
    const CUT_WHOLE: [&str; 2] = ["file://", "data:"];
    let ends_text = |letter: char| letter.is_whitespace() || "\"'`".contains(letter);
    let ends_address = |letter: char| ends_text(letter) || "<>()[]{}".contains(letter);
    let starts_with = |rest: &str, start: &str| {
        let rest = rest.as_bytes();
        rest.len() >= start.len() && rest[..start.len()].eq_ignore_ascii_case(start.as_bytes())
    };
    let mut cut = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(letter) = rest.chars().next() {
        let is_start_of_word = !cut.ends_with(|letter: char| letter.is_alphanumeric());
        let keeps_host = KEEP_HOST.into_iter().find(|start| starts_with(rest, start));
        let cuts_whole = CUT_WHOLE.into_iter().find(|start| starts_with(rest, start));
        match (keeps_host, cuts_whole) {
            (Some(start), _) if is_start_of_word => {
                let address_end = rest.find(ends_address).unwrap_or(rest.len());
                // Such as the colon after it, in a sentence.
                let address_end = rest[..address_end]
                    .trim_end_matches(['.', ',', ':', ';', '!', '?'])
                    .len();
                let after_start = &rest[start.len()..address_end];
                let host_end = after_start
                    .find(['/', '?', '#'])
                    .unwrap_or(after_start.len());
                cut.push_str(&rest[..start.len() + host_end]);
                if host_end < after_start.len() {
                    cut.push_str("/…");
                }
                rest = &rest[address_end..];
            }
            // Such a page can have any letter but a space.
            (_, Some(start)) if is_start_of_word => {
                let address_end = rest.find(ends_text).unwrap_or(rest.len());
                cut.push_str(&rest[..start.len()]);
                if address_end > start.len() {
                    cut.push('…');
                }
                rest = &rest[address_end..];
            }
            _ => {
                cut.push(letter);
                rest = &rest[letter.len_utf8()..];
            }
        }
    }
    cut
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::temporary_folder::TemporaryFolder;

    #[test]
    fn only_the_website_of_an_address_is_kept() {
        let cases = [
            (
                "could not load https://mail.example.com/inbox?id=42: no",
                "could not load https://mail.example.com/…: no",
            ),
            ("at http://127.0.0.1:8080", "at http://127.0.0.1:8080"),
            (
                "\"HTTPS://Example.com/a#b\" failed",
                "\"HTTPS://Example.com/…\" failed",
            ),
            (
                "data:text/html,<h1>Secret</h1> was shown",
                "data:… was shown",
            ),
            ("file:///Users/someone/notes.txt", "file://…"),
            (
                "mod://history and nothing else",
                "mod://history and nothing else",
            ),
            ("not an address: xhttp://a/b", "not an address: xhttp://a/b"),
            ("café https://é.example/ü ok", "café https://é.example/… ok"),
        ];
        for (text, expected) in cases {
            assert_eq!(cut_addresses(text), expected, "{text}");
        }
    }

    #[test]
    fn a_full_log_turns_over_and_three_are_kept() {
        let folder = TemporaryFolder::new();
        let mut log = LogFile::open(folder.path()).unwrap();
        let line = "a".repeat(1024 * 1024);
        for number in 0..18 {
            log.write_line(&format!("{number} {line}"));
        }
        let read = |name: &str| fs::read_to_string(folder.path().join(name)).unwrap();
        let first_numbers = |name: &str| -> Vec<String> {
            let lines = read(name);
            let numbers = lines
                .lines()
                .map(|line| line.split(' ').nth(2).unwrap().to_string());
            numbers.collect()
        };
        assert_eq!(first_numbers(LOG), ["16", "17"]);
        assert_eq!(first_numbers("browser.1.log"), ["12", "13", "14", "15"]);
        assert_eq!(first_numbers("browser.2.log"), ["8", "9", "10", "11"]);
        assert!(!folder.path().join("browser.3.log").exists());
        for name in [LOG, "browser.1.log", "browser.2.log"] {
            assert!(read(name).len() as u64 <= LARGEST_LOG, "{name}");
        }
    }

    #[test]
    fn a_crash_since_the_last_start_is_found_once() {
        let folder = TemporaryFolder::new();
        let path = folder.path();
        assert_eq!(find_crash_since_last_start(path), None);
        fs::write(path.join("crash-2026-01-01-000000.txt"), "old").unwrap();
        // macOS keeps the time of a change to the nanosecond.
        thread::sleep(Duration::from_millis(10));
        File::create(path.join(LAST_START)).unwrap();
        assert_eq!(find_crash_since_last_start(path), None);
        thread::sleep(Duration::from_millis(10));
        let newer = path.join("crash-2026-01-02-000000.txt");
        fs::write(&newer, "new").unwrap();
        fs::write(path.join("crash-notes.md"), "not a report").unwrap();
        assert_eq!(find_crash_since_last_start(path), Some(newer));
    }

    #[test]
    fn a_time_is_written_in_the_local_format() {
        let time = format_time(c"%Y-%m-%d-%H%M%S");
        assert_eq!(time.len(), 17, "{time}");
        assert!(time.starts_with("20"), "{time}");
    }
}
