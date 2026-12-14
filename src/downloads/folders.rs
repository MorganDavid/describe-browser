//! Which folders a mod may choose for a download.

use std::{
    ffi::OsStr,
    fs,
    path::{Component, Path, PathBuf},
};

/// Where files go, and where mods must never put one.
pub struct FoldersForDownloads {
    pub home: PathBuf,
    /// For files that aren't complete. Only this box uses it, and it empties it.
    pub unfinished: PathBuf,
    /// A file from a website could be run by itself in one of these, or change what the
    /// browser does.
    pub never: Vec<PathBuf>,
}

impl FoldersForDownloads {
    pub(super) fn usual(&self) -> PathBuf {
        self.home.join("Downloads")
    }

    /// Understands a folder that a mod chose, or says why it can't be used. It may not be
    /// there yet.
    pub(super) fn check(&self, folder: &str) -> Result<PathBuf, String> {
        let path = match folder.strip_prefix('~') {
            Some("") => self.home.clone(),
            Some(rest) if rest.starts_with('/') => self.home.join(rest.trim_start_matches('/')),
            _ => PathBuf::from(folder),
        };
        if !path.is_absolute() || path.components().any(|it| it == Component::ParentDir) {
            return Err(format!(
                "`folder` must be a full path, or start with ~/, and have no .. in it, but got \
                 {folder:?}"
            ));
        }
        // As it is written, and where links lead.
        for path in [&path, &follow_links(&path)] {
            self.refuse_if_never(path, folder)?;
        }
        Ok(path)
    }

    fn refuse_if_never(&self, path: &Path, folder: &str) -> Result<(), String> {
        let library = self.home.join("Library");
        let mut never = self.never.iter().chain([&self.unfinished, &library]);
        let is_in_one =
            never.any(|never| is_inside(path, never) || is_inside(path, &follow_links(never)));
        let is_hidden = path
            .components()
            .any(|it| matches!(it, Component::Normal(name) if is_hidden(name)));
        if is_in_one || is_hidden {
            return Err(format!(
                "a mod can't save files in {folder:?}. Not allowed are hidden folders, ~/Library, \
                 and the folders of the browser and of your setup"
            ));
        }
        Ok(())
    }
}

fn is_hidden(name: &OsStr) -> bool {
    name.as_encoded_bytes().starts_with(b".")
}

/// Most disks don't care about capital letters.
fn is_inside(path: &Path, folder: &Path) -> bool {
    let lowercase = |path: &Path| PathBuf::from(path.to_string_lossy().to_lowercase());
    lowercase(path).starts_with(lowercase(folder))
}

/// The end of the path may not be there yet.
fn follow_links(path: &Path) -> PathBuf {
    for known in path.ancestors() {
        if let Ok(resolved) = fs::canonicalize(known) {
            let rest = path.strip_prefix(known).unwrap_or(Path::new(""));
            return resolved.join(rest);
        }
    }
    path.into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::temporary_folder::TemporaryFolder;

    #[test]
    fn a_mod_can_not_choose_where_a_file_could_run() {
        let folder = TemporaryFolder::new();
        let home = folder.path().join("home");
        let setup = home.join("my-setup");
        for name in ["Documents", "Library/LaunchAgents", ".ssh", "my-setup/mods"] {
            fs::create_dir_all(home.join(name)).unwrap();
        }
        for (link, target) in [("to-setup", "my-setup"), ("to-ssh", ".ssh")] {
            std::os::unix::fs::symlink(home.join(target), home.join(link)).unwrap();
        }
        let folders = FoldersForDownloads {
            unfinished: home.join("unfinished"),
            never: vec![setup.clone()],
            home: home.clone(),
        };
        for (allowed, expected) in [
            ("~", home.clone()),
            ("~/Documents/PDFs/2026", home.join("Documents/PDFs/2026")),
            ("/Volumes/Disk", "/Volumes/Disk".into()),
        ] {
            assert_eq!(folders.check(allowed), Ok(expected));
        }
        let in_setup = setup.join("mods").display().to_string();
        for refused in [
            "",
            "Documents",
            "~someone/Documents",
            "~/Documents/../.ssh",
            "~/.ssh",
            "~/Documents/.hidden/more",
            "~/Library/LaunchAgents",
            "~/library/launchagents",
            "~/my-setup",
            "~/MY-SETUP/mods/new",
            "~/to-setup/mods",
            "~/to-ssh/new",
            "~/unfinished",
            &in_setup,
        ] {
            assert!(folders.check(refused).is_err(), "{refused}");
        }
    }
}
