//! A site mod runs from a copy of its folder. So what was checked is what runs, and the
//! web engine never sees half of a save. The copy leaves out the mod's skills for agents, so
//! no page can read them.

use crate::mod_finder::{FOLDER_OF_SKILLS_FOR_AGENTS, MANIFEST_OF_SITE_MODS};
use anyhow::{Context as _, Result, bail, ensure};
use std::{
    fs::{self, DirBuilder},
    os::unix::fs::DirBuilderExt,
    path::{Component, Path, PathBuf},
};
use uuid::Uuid;

const MOST_FILES: usize = 10_000;
const MOST_BYTES: u64 = 200 * 1024 * 1024;

/// A folder for copies. It goes away with this, or when the app quits.
pub(super) struct FolderForCopies(PathBuf);

impl FolderForCopies {
    pub fn new() -> Self {
        let name = format!("describe-browser-site-mods-{}", Uuid::now_v7());
        Self(std::env::temp_dir().join(name))
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    /// For when the app quits, because then nothing is dropped.
    pub fn delete(&self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

impl Drop for FolderForCopies {
    fn drop(&mut self) {
        self.delete();
    }
}

/// Deleted when this is dropped. The web engine reads files from it at any time, so it
/// must stay for as long as the mod runs.
pub(super) struct CopyOfSiteMod {
    folder: PathBuf,
    original: PathBuf,
}

impl CopyOfSiteMod {
    /// Errors name the mod's own files. Slow if there are many, so don't call this on the
    /// main thread.
    pub fn make(original: &Path, folder_for_copies: &Path) -> Result<Self> {
        let folder = folder_for_copies.join(Uuid::now_v7().to_string());
        // Only for you, because everyone can read the folder for temporary files on
        // some systems.
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&folder)
            .with_context(|| format!("could not create {}", folder.display()))?;
        let copy = Self {
            // WebKit names files this way.
            folder: folder.canonicalize()?,
            original: original.into(),
        };
        let mut limits = Limits {
            files: MOST_FILES,
            bytes: MOST_BYTES,
        };
        copy.copy_folder(Path::new(""), &mut limits)?;
        Ok(copy)
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    pub fn read_manifest(&self) -> Result<String> {
        let name = Path::new(MANIFEST_OF_SITE_MODS);
        fs::read_to_string(self.folder.join(name))
            .with_context(|| format!("could not read {}", self.original.join(name).display()))
    }

    /// Changes only the copy.
    pub fn replace_manifest(&self, text: &str) -> Result<()> {
        fs::write(self.folder.join(MANIFEST_OF_SITE_MODS), text)
            .context("could not write the copy of the mod")
    }

    /// Where a file that the manifest names is in the copy, if it is there. A web
    /// extension may put a `/` in front.
    pub fn find_file(&self, name: &str) -> Option<PathBuf> {
        let name = Path::new(name.trim_start_matches('/'));
        let is_inside = name
            .components()
            .all(|part| matches!(part, Component::Normal(_) | Component::CurDir));
        let file = self.folder.join(name);
        (is_inside && file.is_file()).then_some(file)
    }

    fn copy_folder(&self, folder: &Path, limits: &mut Limits) -> Result<()> {
        let shown = self.original.join(folder);
        let could_not_read = || format!("could not read {}", shown.display());
        for entry in fs::read_dir(&shown).with_context(could_not_read)? {
            let entry = entry.with_context(could_not_read)?;
            if entry.file_name().to_string_lossy().starts_with('.') {
                continue; // Such as `.git`.
            }
            let is_folder_of_skills = folder.as_os_str().is_empty()
                && entry.file_name() == FOLDER_OF_SKILLS_FOR_AGENTS;
            if is_folder_of_skills {
                continue; // For agents, never for pages.
            }
            let path = folder.join(entry.file_name());
            let copy = self.folder.join(&path);
            // Says what a link itself is, and not what it leads to.
            let details = entry.metadata().with_context(could_not_read)?;
            if details.is_dir() {
                fs::create_dir(&copy)
                    .with_context(|| format!("could not copy {}", path.display()))?;
                self.copy_folder(&path, limits)?;
            } else if details.is_file() {
                limits.count(details.len())?;
                fs::copy(entry.path(), &copy)
                    .with_context(|| format!("could not copy {}", entry.path().display()))?;
            } else {
                bail!(
                    "{} is a link or a special file. A site mod can only have ordinary files",
                    entry.path().display()
                );
            }
        }
        Ok(())
    }
}

impl Drop for CopyOfSiteMod {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.folder).ok();
    }
}

/// What may still be copied.
struct Limits {
    files: usize,
    bytes: u64,
}

impl Limits {
    fn count(&mut self, bytes: u64) -> Result<()> {
        ensure!(self.files > 0, "it has more than {MOST_FILES} files");
        self.files -= 1;
        let most = MOST_BYTES / 1024 / 1024;
        self.bytes = self
            .bytes
            .checked_sub(bytes)
            .with_context(|| format!("it is larger than {most} MB"))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::temporary_folder::TemporaryFolder;
    use std::os::unix::fs::symlink;

    #[test]
    fn a_change_in_the_folder_does_not_reach_the_copy() {
        let folder = TemporaryFolder::new();
        folder.write("original/manifest.json", "first");
        folder.write("original/a/b.js", "b");
        folder.write("original/.git/config", "");
        folder.write("original/skills/x/SKILL.md", "for agents only");
        folder.write("original/a/skills/kept.js", "");
        let original = folder.path().join("original");
        let copy = CopyOfSiteMod::make(&original, &folder.path().join("copies")).unwrap();
        folder.write("original/manifest.json", "second");
        assert_eq!(copy.read_manifest().unwrap(), "first");
        assert!(!copy.folder().join(".git").exists());
        assert!(!copy.folder().join("skills").exists());
        assert!(copy.folder().join("a/skills/kept.js").exists());
        for name in ["a/b.js", "/a/b.js", "./a/b.js"] {
            assert_eq!(
                copy.find_file(name),
                Some(copy.folder().join("a/b.js")),
                "{name}"
            );
        }
        for name in ["a", "c.js", "../original/a/b.js", "a/../a/b.js", ""] {
            assert_eq!(copy.find_file(name), None, "{name}");
        }
        let place = copy.folder().to_path_buf();
        drop(copy);
        assert!(!place.exists());
    }

    #[test]
    fn a_link_is_refused_and_leaves_nothing_behind() {
        let folder = TemporaryFolder::new();
        folder.write("secret.txt", "secret");
        folder.write("original/manifest.json", "{}");
        folder.write("original/sub/x.js", "");
        let original = folder.path().join("original");
        let copies = folder.path().join("copies");
        for (target, name) in [
            ("secret.txt", "a.js"),
            ("original/sub", "folder"),
            ("no", "b"),
        ] {
            let link = original.join(name);
            symlink(folder.path().join(target), &link).unwrap();
            let error = CopyOfSiteMod::make(&original, &copies).err().unwrap();
            let expected = format!("{} is a link", link.display());
            assert!(error.to_string().contains(&expected), "{error}");
            fs::remove_file(link).unwrap();
        }
        assert_eq!(fs::read_dir(copies).unwrap().count(), 0);
    }

    #[test]
    fn a_mod_can_not_be_endless() {
        let mut limits = Limits {
            files: 2,
            bytes: 10,
        };
        limits.count(5).unwrap();
        assert!(limits.count(6).unwrap_err().to_string().contains("200 MB"));
        let mut limits = Limits {
            files: 1,
            bytes: 10,
        };
        limits.count(5).unwrap();
        assert!(
            limits
                .count(5)
                .unwrap_err()
                .to_string()
                .contains("10000 files")
        );
    }
}
