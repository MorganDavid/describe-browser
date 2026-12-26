//! The secret of each shell, and the small script that puts it in the shell's environment.
//! The terminal library can only be given a command, so the command is this script. It
//! deletes itself, and becomes your login shell. See "The secret" in
//! plans/39-terminals-plan.md, and experiment 3 in plans/39-terminals-experiment-results.md.

use std::{
    ffi::CStr,
    fs,
    io::Write as _,
    os::unix::fs::{
        DirBuilderExt as _, MetadataExt as _, OpenOptionsExt as _, PermissionsExt as _,
    },
    path::{Path, PathBuf},
};

/// The name every program started from a terminal's shell can read the secret by.
pub const NAME_OF_THE_SECRET_IN_THE_ENVIRONMENT: &str = "DESCRIBE_TERMINAL_SECRET";
/// The setup folder of the browser, which isn't secret. `describe-browser mcp` finds the
/// browser with it.
pub const NAME_OF_THE_SETUP_FOLDER_IN_THE_ENVIRONMENT: &str = "DESCRIBE_SETUP_FOLDER";
/// When the user database names no shell.
const SHELL_WHEN_NONE_IS_KNOWN: &str = "/bin/zsh";
/// Of the system's randomness, written as twice as many hex digits.
const BYTES_IN_A_SECRET: usize = 32;

/// Known only to one shell, what it starts, and the Terminals box.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(String);

impl Secret {
    /// 32 random bytes from the system, as 64 hex digits.
    pub fn make_fresh_secret_from_the_randomness_of_the_system() -> Result<Self, String> {
        let mut bytes = [0u8; BYTES_IN_A_SECRET];
        // SAFETY: the buffer is as long as we say, and getentropy allows up to 256 bytes.
        let result = unsafe { libc::getentropy(bytes.as_mut_ptr().cast(), bytes.len()) };
        if result != 0 {
            return Err(format!(
                "the system gave no random bytes for its secret: {}",
                std::io::Error::last_os_error()
            ));
        }
        Ok(Self(
            bytes.iter().map(|byte| format!("{byte:02x}")).collect(),
        ))
    }

    pub fn as_text(&self) -> &str {
        &self.0
    }

    /// Takes as long whatever the text is, so that the time doesn't tell how much was right.
    pub fn is_the_same_as(&self, text: &str) -> bool {
        let (ours, theirs) = (self.0.as_bytes(), text.as_bytes());
        let differences = ours
            .iter()
            .zip(theirs)
            .fold(0, |all, (one, other)| all | (one ^ other));
        ours.len() == theirs.len() && differences == 0
    }
}

impl std::fmt::Debug for Secret {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // So that it is never in a log.
        formatter.write_str("Secret(…)")
    }
}

/// The folder for start scripts. Only you can open it.
pub struct FolderOfStartScripts {
    folder: PathBuf,
}

/// A start script on disk, until its shell has started and deleted it.
pub struct WrittenStartScript {
    pub path: PathBuf,
    /// What the terminal runs.
    pub command: String,
}

impl FolderOfStartScripts {
    /// Deletes what earlier runs left there, such as after a crash. Then nothing is in it
    /// but scripts of shells that are starting now.
    pub fn new(folder: PathBuf) -> Self {
        let this = Self { folder };
        if this.make_sure_only_you_can_open_the_folder().is_ok() {
            this.delete_every_script_left_behind();
        }
        this
    }

    fn delete_every_script_left_behind(&self) {
        let Ok(entries) = fs::read_dir(&self.folder) else {
            return;
        };
        for entry in entries.flatten() {
            // Nothing else is ever written there.
            fs::remove_file(entry.path()).ok();
        }
    }

    /// Makes it if it isn't there. Fails if it isn't a real folder, or someone else can open it.
    fn make_sure_only_you_can_open_the_folder(&self) -> Result<(), String> {
        let folder = &self.folder;
        let shown = folder.display();
        let mut builder = fs::DirBuilder::new();
        builder.recursive(true).mode(0o700);
        builder
            .create(folder)
            .map_err(|error| format!("couldn't make the folder {shown}: {error}"))?;
        let metadata = fs::symlink_metadata(folder)
            .map_err(|error| format!("couldn't look at the folder {shown}: {error}"))?;
        // SAFETY: getuid can't fail.
        let you = unsafe { libc::getuid() };
        if !metadata.is_dir() || metadata.uid() != you {
            return Err(format!("{shown} isn't a folder of yours"));
        }
        if metadata.mode() & 0o777 != 0o700 {
            fs::set_permissions(folder, fs::Permissions::from_mode(0o700))
                .map_err(|error| format!("couldn't close the folder {shown} to others: {error}"))?;
        }
        Ok(())
    }

    /// The script that gives the shell `secret` and the setup folder, deletes itself and becomes
    /// your login shell, in `folder_where_it_starts`, or in your home folder if that is gone.
    /// Only you can read it.
    pub fn write_start_script(
        &self,
        secret: &Secret,
        setup_folder: &Path,
        folder_where_it_starts: &Path,
    ) -> Result<WrittenStartScript, String> {
        self.make_sure_only_you_can_open_the_folder()?;
        let name = Secret::make_fresh_secret_from_the_randomness_of_the_system()?;
        let path = self
            .folder
            .join(format!("start-{}.sh", &name.as_text()[..16]));
        let shell = find_login_shell_of_the_user();
        let name_of_shell = shell.rsplit('/').next().unwrap_or("zsh");
        let quoted_path = quote_for_bash(&path.to_string_lossy());
        let script = format!(
            "# Describe's start script for one terminal. It deletes itself.\n\
             export {NAME_OF_THE_SECRET_IN_THE_ENVIRONMENT}={secret}\n\
             export {NAME_OF_THE_SETUP_FOLDER_IN_THE_ENVIRONMENT}={setup_folder}\n\
             /bin/rm -f -- {quoted_path}\n\
             cd -- {folder_where_it_starts} 2>/dev/null || cd ~ || cd /\n\
             exec -a {dash_name} {shell}\n",
            secret = secret.as_text(),
            setup_folder = quote_for_bash(&setup_folder.to_string_lossy()),
            folder_where_it_starts = quote_for_bash(&folder_where_it_starts.to_string_lossy()),
            dash_name = quote_for_bash(&format!("-{name_of_shell}")),
            shell = quote_for_bash(&shell),
        );
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)
            .map_err(|error| format!("couldn't write {}: {error}", path.display()))?;
        file.write_all(script.as_bytes())
            .map_err(|error| format!("couldn't write {}: {error}", path.display()))?;
        Ok(WrittenStartScript {
            command: format!("/bin/bash {quoted_path}"),
            path,
        })
    }

    /// For a shell that didn't start, so that the script doesn't wait there with its secret.
    pub fn delete_start_script(script: &WrittenStartScript) {
        fs::remove_file(&script.path).ok();
    }

    #[cfg(test)]
    pub fn folder(&self) -> &Path {
        &self.folder
    }
}

/// From the user database, not from `$SHELL`, which an app started from the Finder may lack.
/// Call it on the main thread.
pub fn find_login_shell_of_the_user() -> String {
    // SAFETY: getpwuid returns either null or an entry that stays valid until the next call,
    // and this copies what it needs at once. Everything happens on the main thread.
    unsafe {
        let entry = libc::getpwuid(libc::getuid());
        if !entry.is_null() && !(*entry).pw_shell.is_null() {
            let shell = CStr::from_ptr((*entry).pw_shell).to_string_lossy();
            if Path::new(&*shell).is_absolute() {
                return shell.into_owned();
            }
        }
    }
    SHELL_WHEN_NONE_IS_KNOWN.into()
}

/// In single quotes, for bash.
fn quote_for_bash(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::temporary_folder::TemporaryFolder;

    #[test]
    fn each_secret_is_new_and_64_hex_digits() {
        let one = Secret::make_fresh_secret_from_the_randomness_of_the_system().unwrap();
        let other = Secret::make_fresh_secret_from_the_randomness_of_the_system().unwrap();
        assert_eq!(one.as_text().len(), 64);
        assert!(one.as_text().bytes().all(|byte| byte.is_ascii_hexdigit()));
        assert!(one != other);
        assert!(one.is_the_same_as(one.as_text()));
        assert!(!one.is_the_same_as(other.as_text()));
        assert!(!one.is_the_same_as(&one.as_text()[..63]));
        assert_eq!(format!("{one:?}"), "Secret(…)");
    }

    #[test]
    fn a_script_is_only_yours_and_becomes_the_login_shell() {
        let temporary = TemporaryFolder::new();
        let folder = FolderOfStartScripts::new(temporary.path().join("start-scripts"));
        let secret = Secret::make_fresh_secret_from_the_randomness_of_the_system().unwrap();
        let script = folder.write_start_script(&secret, Path::new("/the setup's folder"), temporary.path()).unwrap();
        let text = fs::read_to_string(&script.path).unwrap();
        assert!(text.contains(&format!(
            "export DESCRIBE_TERMINAL_SECRET={}\n",
            secret.as_text()
        )));
        assert!(text.contains("export DESCRIBE_SETUP_FOLDER='/the setup'\\''s folder'\n"));
        assert!(text.contains("/bin/rm -f -- '"));
        let shell = find_login_shell_of_the_user();
        let name = shell.rsplit('/').next().unwrap();
        assert!(
            text.ends_with(&format!("exec -a '-{name}' '{shell}'\n")),
            "{text}"
        );
        assert!(!script.command.contains(secret.as_text()));
        assert_eq!(
            script.command,
            format!("/bin/bash '{}'", script.path.display())
        );
        let mode = |path: &Path| fs::metadata(path).unwrap().mode() & 0o777;
        assert_eq!(mode(&script.path), 0o600);
        assert_eq!(mode(folder.folder()), 0o700);
    }

    #[test]
    fn the_script_deletes_itself_and_gives_the_shell_its_secret() {
        let temporary = TemporaryFolder::new();
        let folder = FolderOfStartScripts::new(temporary.path().join("start-scripts"));
        let secret = Secret::make_fresh_secret_from_the_randomness_of_the_system().unwrap();
        let script = folder.write_start_script(&secret, Path::new("/the setup's folder"), temporary.path()).unwrap();
        // The end execs the login shell, which a test can't wait for. Up to there it is run.
        let text = fs::read_to_string(&script.path).unwrap();
        let without_shell = text.lines().filter(|line| !line.starts_with("exec "));
        let probe = format!(
            "{}\nprintf %s \"${NAME_OF_THE_SECRET_IN_THE_ENVIRONMENT} ${NAME_OF_THE_SETUP_FOLDER_IN_THE_ENVIRONMENT}\"",
            without_shell.collect::<Vec<_>>().join("\n")
        );
        fs::write(&script.path, &probe).unwrap();
        let output = std::process::Command::new("/bin/bash")
            .arg(&script.path)
            .output()
            .unwrap();
        let given = format!("{} /the setup's folder", secret.as_text());
        assert_eq!(String::from_utf8(output.stdout).unwrap(), given);
        assert!(!script.path.exists());
    }

    #[test]
    fn the_shell_starts_in_the_folder_it_is_told_or_at_home_if_that_is_gone() {
        let temporary = TemporaryFolder::new();
        let folder = FolderOfStartScripts::new(temporary.path().join("start-scripts"));
        let start_in = temporary.path().join("the user's scratchpad");
        fs::create_dir(&start_in).unwrap();
        let find_where_it_starts = || {
            let secret = Secret::make_fresh_secret_from_the_randomness_of_the_system().unwrap();
            let script = folder
                .write_start_script(&secret, Path::new("/setup"), &start_in)
                .unwrap();
            let text = fs::read_to_string(&script.path).unwrap();
            let (before_shell, _) = text.split_once("exec ").unwrap();
            let output = std::process::Command::new("/bin/bash")
                .args(["-c", &format!("{before_shell}pwd -P")])
                .env("HOME", temporary.path())
                .output()
                .unwrap();
            PathBuf::from(String::from_utf8(output.stdout).unwrap().trim_end())
        };
        let resolved = fs::canonicalize(&start_in).unwrap();
        assert_eq!(find_where_it_starts(), resolved);
        fs::remove_dir(&start_in).unwrap();
        assert_eq!(find_where_it_starts(), resolved.parent().unwrap());
    }

    #[test]
    fn scripts_left_behind_are_deleted_and_a_folder_open_to_others_is_closed() {
        let temporary = TemporaryFolder::new();
        let path = temporary.path().join("start-scripts");
        fs::create_dir_all(&path).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        fs::write(path.join("start-left-after-a-crash.sh"), "export …").unwrap();
        let folder = FolderOfStartScripts::new(path.clone());
        assert_eq!(fs::read_dir(&path).unwrap().count(), 0);
        assert_eq!(fs::metadata(&path).unwrap().mode() & 0o777, 0o700);
        let secret = Secret::make_fresh_secret_from_the_randomness_of_the_system().unwrap();
        let script = folder.write_start_script(&secret, Path::new("/the setup's folder"), temporary.path()).unwrap();
        FolderOfStartScripts::delete_start_script(&script);
        assert!(!script.path.exists());
    }

    #[test]
    fn a_link_in_place_of_the_folder_is_refused() {
        let temporary = TemporaryFolder::new();
        let elsewhere = temporary.path().join("elsewhere");
        fs::create_dir_all(&elsewhere).unwrap();
        let link = temporary.path().join("start-scripts");
        std::os::unix::fs::symlink(&elsewhere, &link).unwrap();
        let folder = FolderOfStartScripts::new(link);
        let secret = Secret::make_fresh_secret_from_the_randomness_of_the_system().unwrap();
        let error = folder.write_start_script(&secret, Path::new("/the setup's folder"), temporary.path()).err().unwrap();
        assert!(error.contains("isn't a folder of yours"), "{error}");
        assert_eq!(fs::read_dir(&elsewhere).unwrap().count(), 0);
    }
}
