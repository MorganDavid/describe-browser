//! What a mod may do beyond the browser itself, such as reach a website. Its `mod.json`
//! lists it, and nobody is asked.

use anyhow::{Context as _, Result, bail, ensure};
use std::{
    fmt,
    path::{Component, Path, PathBuf},
};

/// One thing that a mod can't do unless its `mod.json` lists it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Permission {
    /// Talk to this one website or service.
    Network(String),
    /// Read and change everything in this folder.
    Files(PathBuf),
    ReadClipboard,
    WriteClipboard,
    ShowNotifications,
}

impl Permission {
    /// Understands one of the `permissions` in a `mod.json`.
    pub fn understand(text: &str, home_folder: &Path) -> Result<Self> {
        match text.split_once(':') {
            Some(("network", host)) => {
                let is_name = |part: &str| {
                    let mut letters = part.chars();
                    !part.is_empty() && letters.all(|it| it.is_ascii_alphanumeric() || it == '-')
                };
                let is_host = host.split('.').all(is_name);
                ensure!(
                    is_host,
                    "\"{text}\": write only the name of one website, such as \
                     \"network:api.github.com\""
                );
                Ok(Self::Network(host.to_ascii_lowercase()))
            }
            Some(("files", folder)) => Ok(Self::Files(
                understand_folder(folder, home_folder).with_context(|| format!("\"{text}\""))?,
            )),
            Some(("clipboard", "read")) => Ok(Self::ReadClipboard),
            Some(("clipboard", "write")) => Ok(Self::WriteClipboard),
            None if text == "notifications" => Ok(Self::ShowNotifications),
            _ => bail!(
                "\"{text}\" isn't a permission. There are \
                 \"network:api.example.com\", \"files:~/Some Folder\", \"clipboard:read\", \
                 \"clipboard:write\" and \"notifications\""
            ),
        }
    }

    /// As in a `mod.json`, with whole paths.
    pub fn as_written(&self) -> String {
        match self {
            Self::Network(host) => format!("network:{host}"),
            Self::Files(folder) => format!("files:{}", folder.display()),
            Self::ReadClipboard => "clipboard:read".into(),
            Self::WriteClipboard => "clipboard:write".into(),
            Self::ShowNotifications => "notifications".into(),
        }
    }
}

/// For error messages.
impl fmt::Display for Permission {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Network(host) => write!(formatter, "exchange data with {host}"),
            Self::Files(folder) => {
                write!(formatter, "read and change files in {}", folder.display())
            }
            Self::ReadClipboard => write!(formatter, "read what you copied"),
            Self::WriteClipboard => write!(formatter, "replace what you copied"),
            Self::ShowNotifications => write!(formatter, "show notifications"),
        }
    }
}

/// Refuses folders that would give away much more than anyone expects.
fn understand_folder(folder: &str, home_folder: &Path) -> Result<PathBuf> {
    let path = match folder.strip_prefix("~/") {
        Some(inside) => home_folder.join(inside),
        None => PathBuf::from(folder),
    };
    let mut parts = path.components();
    ensure!(
        path.is_absolute() && parts.all(|part| part != Component::ParentDir),
        "write a whole path, such as \"files:~/Documents/Notes\", without \"..\""
    );
    // Removes a slash at the end and the like, so that each folder has one name.
    let path: PathBuf = path.components().collect();
    refuse_private_folder(&path, home_folder)?;
    // Also where it really is: it may be a link, or have other capitals.
    if let (Ok(path), Ok(home_folder)) = (path.canonicalize(), home_folder.canonicalize()) {
        refuse_private_folder(&path, &home_folder)?;
    }
    Ok(path)
}

fn refuse_private_folder(path: &Path, home_folder: &Path) -> Result<()> {
    ensure!(
        !home_folder.starts_with(path),
        "a mod can't get your whole home folder. Choose a folder in it"
    );
    let first = path.strip_prefix(home_folder).ok();
    let first = first.and_then(|inside| inside.components().next());
    let first = first.map(|name| name.as_os_str().to_string_lossy().to_lowercase());
    // What apps know about you, and hidden folders, which often hold keys.
    let is_private = first.is_some_and(|name| name == "library" || name.starts_with('.'));
    ensure!(
        !is_private,
        "a mod can't get this folder, because apps keep settings and passwords there"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::temporary_folder::TemporaryFolder;

    fn understand(text: &str) -> Result<Permission> {
        Permission::understand(text, Path::new("/Users/you"))
    }

    #[test]
    fn permissions_are_understood() {
        let notes = Permission::Files("/Users/you/Notes".into());
        for (text, expected) in [
            (
                "network:API.github.com",
                Permission::Network("api.github.com".into()),
            ),
            ("files:~/Notes/", notes.clone()),
            ("files:/Users/you/Notes", notes),
            ("clipboard:read", Permission::ReadClipboard),
            ("clipboard:write", Permission::WriteClipboard),
            ("notifications", Permission::ShowNotifications),
        ] {
            assert_eq!(understand(text).unwrap(), expected, "{text}");
        }
    }

    #[test]
    fn too_much_is_refused() {
        for text in [
            "network",
            "network:",
            "network:*",
            "network:*.github.com",
            "network:https://github.com",
            "network:github.com/path",
            "files:",
            "files:Notes",
            "files:/",
            "files:~/",
            "files:/Users",
            "files:/Users/you",
            "files:~/Notes/../..",
            "files:~/Library/Cookies",
            "files:~/library",
            "files:~/.ssh",
            "files:~/.aws/keys",
            "clipboard",
            "camera",
        ] {
            assert!(understand(text).is_err(), "{text}");
        }
    }

    #[test]
    fn a_link_to_a_private_folder_is_refused() {
        let home = TemporaryFolder::new();
        home.write(".ssh/key", "secret");
        home.write("Real Notes/a", "b");
        for (link, to) in [("Keys", ".ssh"), ("Notes", "Real Notes")] {
            let (link, to) = (home.path().join(link), home.path().join(to));
            std::os::unix::fs::symlink(to, link).unwrap();
        }
        assert!(Permission::understand("files:~/Keys", home.path()).is_err());
        assert!(Permission::understand("files:~/Notes", home.path()).is_ok());
    }
}
