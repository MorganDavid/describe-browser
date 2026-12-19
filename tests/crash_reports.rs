//! Crashes the browser on purpose, which only a debug build can, and reads what it wrote. It
//! crashes before it opens a window, so this is quick.

#[path = "../src/temporary_folder.rs"]
#[allow(dead_code)]
mod temporary_folder;

use std::{fs, process::Command};
use temporary_folder::TemporaryFolder;

#[test]
fn a_crash_leaves_a_report_and_a_log() {
    let folder = TemporaryFolder::new();
    let home = folder.path().join("home");
    fs::create_dir_all(&home).unwrap();
    folder.write("setup/settings.json", "{}");
    let crashed = Command::new(env!("CARGO_BIN_EXE_describe-browser"))
        .env("HOME", &home)
        .arg("--config")
        .arg(folder.path().join("setup"))
        .arg("--crash-on-purpose")
        .output()
        .unwrap();
    assert!(!crashed.status.success());
    // What the terminal shows is the same as before.
    let terminal = String::from_utf8_lossy(&crashed.stderr);
    assert!(terminal.contains("crashed on purpose"), "{terminal}");

    let logs = home.join("Library/Logs/describe-browser");
    let reports: Vec<_> = fs::read_dir(&logs)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|file| {
            file.file_name()
                .unwrap()
                .to_str()
                .unwrap()
                .starts_with("crash-")
        })
        .collect();
    let [report] = reports.as_slice() else {
        panic!("{reports:?}");
    };
    let report = fs::read_to_string(report).unwrap();
    for expected in [
        "Describe crashed: crashed on purpose, with --crash-on-purpose",
        "At: src/main.rs:",
        &format!(
            "Running: Describe {}, macOS Version ",
            env!("CARGO_PKG_VERSION")
        ),
        "Backtrace:",
        "describe_browser::main",
    ] {
        assert!(report.contains(expected), "no {expected:?} in {report}");
    }
    let log = fs::read_to_string(logs.join("browser.log")).unwrap();
    assert!(log.contains("Started. Describe"), "{log}");
    assert!(
        log.contains("Describe crashed: crashed on purpose"),
        "{log}"
    );
    assert!(log.contains("The report is in "), "{log}");
}
