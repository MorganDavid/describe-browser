//! Opens this browser again after it has quit. Two can't run with the same setup at
//! once, so something else must wait in between.

use crate::commands_for_agents::WITHOUT_YOUR_MODS;
use anyhow::{Context as _, Result};
use std::{
    ffi::OsString,
    path::Path,
    process::{Child, Command, Stdio},
};

/// Waits for a process to end, for at most a minute, and then becomes the program. If
/// the process never ends, nothing happens.
const WAIT_AND_OPEN: &str = r#"
process=$1; shift; looks=0
while kill -0 "$process" 2>/dev/null; do
    looks=$((looks + 1)); [ "$looks" -lt 600 ] || exit 1
    sleep 0.1
done
exec "$@"
"#;

/// Call `cx.quit()` after this. The setup folder stays the same.
pub fn open_again_after_quitting(setup_folder: &Path, without_your_mods: bool) -> Result<()> {
    let program = std::env::current_exe().context("could not find the app")?;
    let mut arguments = vec!["--config".into(), setup_folder.into()];
    if without_your_mods {
        arguments.push(WITHOUT_YOUR_MODS.into());
    }
    run_after_exit_of(std::process::id(), &program, &arguments)?;
    Ok(())
}

fn run_after_exit_of(process: u32, program: &Path, arguments: &[OsString]) -> Result<Child> {
    Command::new("/bin/sh")
        .args(["-c", WAIT_AND_OPEN, "sh", &process.to_string()])
        .arg(program)
        .args(arguments)
        .stdin(Stdio::null())
        .spawn()
        .context("could not start the app again")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::temporary_folder::TemporaryFolder;
    use std::{thread::sleep, time::Duration};

    #[test]
    fn it_waits_until_the_other_one_has_gone() {
        let folder = TemporaryFolder::new();
        let file = folder.path().join("a file with spaces");
        let mut running = Command::new("/bin/sleep").arg("60").spawn().unwrap();
        let arguments = [file.clone().into_os_string()];
        let mut waiting =
            run_after_exit_of(running.id(), Path::new("/usr/bin/touch"), &arguments).unwrap();
        sleep(Duration::from_millis(400));
        assert!(!file.exists());
        running.kill().unwrap();
        running.wait().unwrap();
        assert!(waiting.wait().unwrap().success());
        assert!(file.exists());
    }
}
