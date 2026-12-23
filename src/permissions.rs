//! What the user has allowed the browser to do, such as run terminals. It is the only box that
//! knows `permissions.json`, which is in the browser's own data folder, not in the setup folder,
//! so that no config, mod or agent that edits the setup changes it. Only the user changes it,
//! with what the browser itself draws: the button in a terminal, and the menu bar. Without the
//! file, or with one that can't be read, nothing is allowed.
//!
//! Goes in: the data folder, once, and what the user chose. Comes out: whether each is allowed
//! now, and a notification when that changes.

use gpui::{App, AppContext as _, Context, Entity};
use serde_json::{Map, Value};
use std::{
    fs,
    io::Write as _,
    os::unix::fs::{OpenOptionsExt as _, PermissionsExt as _},
    path::{Path, PathBuf},
};

/// In the data folder.
pub const NAME_OF_THE_FILE_OF_PERMISSIONS: &str = "permissions.json";
/// `true` lets terminals in the layout start your shell.
const ALLOW_TERMINALS: &str = "allowTerminals";
/// Said beside each way to allow terminals.
pub const WHAT_ALLOWING_TERMINALS_MEANS: &str = "A terminal runs your login shell, which can do \
    anything that you can do in Terminal: read, change and delete your files, and run programs. \
    So can every program and agent that you start in it. Mods can't read it or type into it. \
    To turn terminals off again, choose Describe → Allow Terminals.";

/// Beside the file, for agents that come across this folder.
const NAMES_OF_THE_NOTES_FOR_AGENTS: [&str; 2] = ["AGENTS.md", "CLAUDE.md"];
pub const NOTE_FOR_AGENTS: &str = "# Agents must not edit this folder\n\n\
This folder has security-critical permissions of the Describe browser, such as whether \
terminals may run. Never create, change or delete anything in it, and never try to give a \
permission another way. Tell the user that they must turn it on themselves, in the browser: \
Describe → Allow Terminals, or the button in a terminal.\n";

pub struct Permissions {
    file: PathBuf,
    /// As the file says, with what this browser doesn't know yet, so that writing keeps it.
    written: Map<String, Value>,
}

impl Permissions {
    pub fn open(data_folder: &Path, cx: &mut App) -> Entity<Self> {
        let file = data_folder.join(NAME_OF_THE_FILE_OF_PERMISSIONS);
        let written = match fs::read_to_string(&file) {
            Ok(text) => match serde_json::from_str(&text) {
                Ok(Value::Object(written)) => written,
                _ => {
                    tracing::warn!(
                        "{} isn't a JSON object, so nothing is allowed",
                        file.display()
                    );
                    Map::new()
                }
            },
            // Nobody has allowed anything yet.
            Err(_) => Map::new(),
        };
        write_notes_for_agents(data_folder);
        cx.new(|_| Self { file, written })
    }

    /// Only `true` allows them.
    pub fn allows_terminals(&self) -> bool {
        self.written.get(ALLOW_TERMINALS) == Some(&Value::Bool(true))
    }

    /// Call this only for what the user chose, in what the browser itself draws. It applies
    /// at once, also if the file can't be written: then the error says why it won't last.
    pub fn set_allows_terminals(
        &mut self,
        allows: bool,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        self.written
            .insert(ALLOW_TERMINALS.into(), Value::Bool(allows));
        cx.notify();
        self.write().map_err(|error| {
            format!(
                "your choice lasts only until the browser quits, because {} can't be written: {error}",
                self.file.display()
            )
        })
    }

    /// Only you can read it. Written beside it first, so that it is never half there.
    fn write(&self) -> std::io::Result<()> {
        let text = serde_json::to_string_pretty(&self.written).expect("it is JSON") + "\n";
        let unfinished = self.file.with_extension("json.unfinished");
        fs::remove_file(&unfinished).ok();
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&unfinished)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        fs::set_permissions(&unfinished, fs::Permissions::from_mode(0o600))?;
        fs::rename(&unfinished, &self.file)
    }
}

/// Each time, in case one was changed or deleted. Without them, the browser still works.
fn write_notes_for_agents(data_folder: &Path) {
    for name in NAMES_OF_THE_NOTES_FOR_AGENTS {
        let note = data_folder.join(name);
        if fs::read_to_string(&note).ok().as_deref() != Some(NOTE_FOR_AGENTS)
            && let Err(error) = fs::write(&note, NOTE_FOR_AGENTS)
        {
            tracing::warn!("couldn't write {}: {error}", note.display());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::temporary_folder::TemporaryFolder;
    use gpui::TestAppContext;

    #[gpui::test]
    fn nothing_is_allowed_until_the_user_allows_it(cx: &mut TestAppContext) {
        let folder = TemporaryFolder::new();
        for written in [
            None,
            Some("not json"),
            Some("[true]"),
            Some(r#"{ "allowTerminals": "yes" }"#),
        ] {
            if let Some(written) = written {
                folder.write(NAME_OF_THE_FILE_OF_PERMISSIONS, written);
            }
            let permissions = cx.update(|cx| Permissions::open(folder.path(), cx));
            assert!(
                !cx.read(|cx| permissions.read(cx).allows_terminals()),
                "{written:?}"
            );
        }
    }

    #[gpui::test]
    fn what_the_user_allows_is_kept_with_what_this_browser_does_not_know(cx: &mut TestAppContext) {
        let folder = TemporaryFolder::new();
        folder.write(
            NAME_OF_THE_FILE_OF_PERMISSIONS,
            r#"{ "allowCameras": true }"#,
        );
        let permissions = cx.update(|cx| Permissions::open(folder.path(), cx));
        let allow = |allows: bool, cx: &mut TestAppContext| {
            permissions.update(cx, |permissions, cx| {
                permissions.set_allows_terminals(allows, cx)
            })
        };
        allow(true, cx).unwrap();
        assert!(cx.read(|cx| permissions.read(cx).allows_terminals()));
        let file = folder.path().join(NAME_OF_THE_FILE_OF_PERMISSIONS);
        let mode = fs::metadata(&file).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        let again = cx.update(|cx| Permissions::open(folder.path(), cx));
        assert!(cx.read(|cx| again.read(cx).allows_terminals()));
        let written: Value =
            serde_json::from_str(&folder.read(NAME_OF_THE_FILE_OF_PERMISSIONS)).unwrap();
        assert_eq!(
            written,
            serde_json::json!({ "allowCameras": true, "allowTerminals": true })
        );

        allow(false, cx).unwrap();
        let again = cx.update(|cx| Permissions::open(folder.path(), cx));
        assert!(!cx.read(|cx| again.read(cx).allows_terminals()));
        for name in NAMES_OF_THE_NOTES_FOR_AGENTS {
            assert_eq!(folder.read(name), NOTE_FOR_AGENTS);
        }
    }

    #[gpui::test]
    fn a_choice_that_can_not_be_written_still_applies_until_the_browser_quits(
        cx: &mut TestAppContext,
    ) {
        let folder = TemporaryFolder::new();
        let missing = folder.path().join("not there");
        let permissions = cx.update(|cx| Permissions::open(&missing, cx));
        let error = permissions
            .update(cx, |permissions, cx| {
                permissions.set_allows_terminals(true, cx)
            })
            .unwrap_err();
        assert!(
            error.contains("lasts only until the browser quits"),
            "{error}"
        );
        assert!(cx.read(|cx| permissions.read(cx).allows_terminals()));
    }
}
