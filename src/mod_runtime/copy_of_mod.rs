//! A mod runs from a copy of its folder, because something must hand its
//! functions their requests. gpui-shell has no way to call them from Rust, and
//! refuses files from outside a mod's folder. So the code that does that is put in
//! the copy. Errors must still name the mod's own files.

use anyhow::{Context as _, Result, ensure};
use std::{
    fs::{self, DirBuilder},
    os::unix::fs::{DirBuilderExt, symlink},
    path::{Path, PathBuf},
    rc::Rc,
};
use uuid::Uuid;

/// Where the start code imports the mod from.
const ENTRY_IN_START_CODE: &str = "ENTRY_OF_THE_MOD";
/// The only files that a mod can import.
const CODE_FILE_TYPES: [&str; 2] = ["js", "mjs"];
/// Copying happens while the window waits, so a mod can't be endless.
const MOST_FILES: usize = 2000;
const DEEPEST_FOLDER: usize = 8;
/// gpui-shell resolves these for every mod. A data mod that used them could never
/// move to another thread.
const MODULES_THAT_DRAW: [&str; 6] = [
    "gpui-kit",
    "gpui-base",
    "gpui-component",
    "gpui-shell",
    "gpui-fps",
    "gpui",
];

/// A folder for copies. It goes away with this, or when the app quits.
pub(super) struct FolderForCopies(PathBuf);

impl FolderForCopies {
    pub fn new() -> Self {
        let name = format!("change-browse-mods-{}", Uuid::now_v7());
        Self(std::env::temp_dir().join(name))
    }

    #[cfg(test)]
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

/// Deleted when this is dropped. Until then the mod can import more of its files.
pub(super) struct CopyOfMod {
    folder: PathBuf,
    start_file: String,
    names: FileNames,
}

impl CopyOfMod {
    /// `start_code` imports the mod from [`ENTRY_IN_START_CODE`]. If the mod doesn't
    /// `may_draw`, importing something that draws is refused.
    pub fn make(
        mod_folder: &Path,
        entry_file: &str,
        start_code: &str,
        may_draw: bool,
        folder_for_copies: &FolderForCopies,
    ) -> Result<Self> {
        ensure!(
            mod_folder.join(entry_file).is_file(),
            "there is no {entry_file}"
        );
        let id = Uuid::now_v7();
        let folder = folder_for_copies.0.join(id.to_string());
        // Only for you, because everyone can read the folder for temporary files on
        // some systems.
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&folder)
            .with_context(|| format!("could not create {}", folder.display()))?;
        // gpui-shell names files this way. So do the links below.
        let folder = folder.canonicalize()?;
        let start_file = format!("start-{id}.js");
        let copy = Self {
            names: FileNames(Some(Rc::new(CopiedFrom {
                copy: folder.display().to_string(),
                original: mod_folder.display().to_string(),
                start_file: start_file.clone(),
            }))),
            folder,
            start_file,
        };
        let mut copying = Copying {
            original: mod_folder.canonicalize()?,
            copy: &copy.folder,
            shown_as: mod_folder,
            may_draw,
            files: 0,
        };
        copying.copy_folder(Path::new(""), 0)?;
        let entry = serde_json::to_string(&format!("./{entry_file}"))?;
        let start_code = start_code.replace(&format!("\"{ENTRY_IN_START_CODE}\""), &entry);
        fs::write(copy.folder.join(&copy.start_file), start_code)?;
        Ok(copy)
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    pub fn start_file(&self) -> &str {
        &self.start_file
    }

    pub fn names(&self) -> &FileNames {
        &self.names
    }
}

impl Drop for CopyOfMod {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.folder).ok();
    }
}

/// Changes errors about a copy into errors about the mod itself. For a mod that
/// isn't a copy, it changes nothing.
#[derive(Clone, Default)]
pub(super) struct FileNames(Option<Rc<CopiedFrom>>);

struct CopiedFrom {
    copy: String,
    original: String,
    start_file: String,
}

impl FileNames {
    pub fn use_original_names(&self, text: &str) -> String {
        let Some(copied_from) = &self.0 else {
            return text.into();
        };
        // The mod's author never wrote the start code, so it isn't in their stack.
        let is_about_the_mod =
            |line: &&str| !(is_stack_line(line) && line.contains(&copied_from.start_file));
        let lines = text.lines().filter(is_about_the_mod);
        let lines: Vec<_> = lines.map(without_version_of_file).collect();
        let text = lines.join("\n");
        text.replace(&copied_from.copy, &copied_from.original)
    }
}

fn is_stack_line(line: &str) -> bool {
    line.trim_start().starts_with("at ")
}

/// gpui-shell adds `?v=` and a number to the names of files that it loads. It
/// doesn't always remove that again.
fn without_version_of_file(line: &str) -> String {
    if is_stack_line(line)
        && let Some((file, rest)) = line.split_once("?v=")
    {
        return format!(
            "{file}{}",
            rest.trim_start_matches(|c: char| c.is_ascii_digit())
        );
    }
    line.into()
}

struct Copying<'a> {
    original: PathBuf,
    copy: &'a Path,
    /// What to call `original` in errors.
    shown_as: &'a Path,
    may_draw: bool,
    files: usize,
}

impl Copying<'_> {
    /// `folder` is relative, and exists in the copy.
    fn copy_folder(&mut self, folder: &Path, depth: usize) -> Result<()> {
        let shown = self.shown_as.join(folder);
        let could_not_read = || format!("could not read {}", shown.display());
        let entries = fs::read_dir(self.original.join(folder)).with_context(could_not_read)?;
        for entry in entries {
            let entry = entry.with_context(could_not_read)?;
            let path = folder.join(entry.file_name());
            let file_type = entry.file_type().with_context(could_not_read)?;
            if entry.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            if file_type.is_symlink() {
                self.copy_link(&path)?;
            } else if file_type.is_dir() {
                if depth < DEEPEST_FOLDER {
                    fs::create_dir(self.copy.join(&path))?;
                    self.copy_folder(&path, depth + 1)?;
                }
            } else if is_code(&path) {
                self.copy_file(&path)?;
            }
        }
        Ok(())
    }

    fn copy_file(&mut self, path: &Path) -> Result<()> {
        self.files += 1;
        ensure!(
            self.files <= MOST_FILES,
            "a mod can have at most {MOST_FILES} files of code"
        );
        let shown = self.shown_as.join(path);
        let code = fs::read(self.original.join(path))
            .with_context(|| format!("could not read {}", shown.display()))?;
        if !self.may_draw
            && let Some((line, module)) = find_import_that_draws(&String::from_utf8_lossy(&code))
        {
            anyhow::bail!(
                "{}:{line}: a data mod can't import \"{module}\", because it never draws. \
                 Only a view mod can",
                shown.display()
            );
        }
        fs::write(self.copy.join(path), code)?;
        Ok(())
    }

    /// A link inside the mod still leads to the same file. One that leads outside
    /// is kept as it is, so that importing it is refused.
    fn copy_link(&self, path: &Path) -> Result<()> {
        let Ok(target) = self.original.join(path).canonicalize() else {
            return Ok(()); // It leads nowhere, so nothing can import it.
        };
        let target = match target.strip_prefix(&self.original) {
            Ok(inside) => self.copy.join(inside),
            Err(_) => target,
        };
        symlink(target, self.copy.join(path))?;
        Ok(())
    }
}

fn is_code(path: &Path) -> bool {
    let file_type = path.extension().unwrap_or_default().to_string_lossy();
    CODE_FILE_TYPES.contains(&file_type.as_ref())
}

/// Returns its line too. This finds mistakes, not attacks: it doesn't understand
/// all of JavaScript.
fn find_import_that_draws(code: &str) -> Option<(usize, &'static str)> {
    for (index, line) in code.lines().enumerate() {
        let line = line.trim_start();
        if line.starts_with("//") || line.starts_with('*') || line.starts_with("/*") {
            continue;
        }
        for module in MODULES_THAT_DRAW {
            for quote in ['"', '\''] {
                let name = format!("{quote}{module}{quote}");
                let is_imported = line.match_indices(&name).any(|(at, _)| {
                    let before = line[..at].trim_end();
                    let before = before.strip_suffix('(').unwrap_or(before).trim_end();
                    let word = before
                        .rsplit(|letter: char| !letter.is_alphanumeric())
                        .next();
                    matches!(word, Some("from" | "import"))
                });
                if is_imported {
                    return Some((index + 1, module));
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::temporary_folder::TemporaryFolder;

    const START_CODE: &str = "import * as file from \"ENTRY_OF_THE_MOD\";";

    #[test]
    fn a_copy_has_the_code_and_goes_away() {
        let folder = TemporaryFolder::new();
        folder.write("mod/src/main.js", "main");
        folder.write("mod/row.mjs", "row");
        folder.write("mod/picture.png", "");
        folder.write("outside.js", "outside");
        symlink("src/main.js", folder.path().join("mod/inside.js")).unwrap();
        symlink("../outside.js", folder.path().join("mod/outside.js")).unwrap();
        // Following this would never end.
        symlink("..", folder.path().join("mod/src/up")).unwrap();

        let copies = FolderForCopies::new();
        let mod_folder = folder.path().join("mod");
        let make = || CopyOfMod::make(&mod_folder, "src/main.js", START_CODE, false, &copies);
        let copy = make().unwrap();
        let read = |file: &str| fs::read_to_string(copy.folder().join(file)).unwrap();
        assert_eq!(read("src/main.js"), "main");
        assert_eq!(read("row.mjs"), "row");
        assert_eq!(
            read(copy.start_file()),
            "import * as file from \"./src/main.js\";"
        );
        assert!(!copy.folder().join("picture.png").exists());
        let leads_to = |file: &str| copy.folder().join(file).canonicalize().unwrap();
        assert_eq!(leads_to("inside.js"), copy.folder().join("src/main.js"));
        assert_eq!(leads_to("outside.js"), folder.path().join("outside.js"));

        let copied_to = copy.folder().to_path_buf();
        drop(copy);
        assert!(!copied_to.exists());
        let another = make().unwrap();
        copies.delete();
        assert!(!another.folder().exists());
    }

    #[test]
    fn errors_name_the_mod_and_not_its_copy() {
        let folder = TemporaryFolder::new();
        folder.write("mod/main.js", "");
        let copies = FolderForCopies::new();
        let mod_folder = folder.path().join("mod");
        let copy = CopyOfMod::make(&mod_folder, "main.js", START_CODE, false, &copies).unwrap();
        let in_copy = |file: &str| copy.folder().join(file).display().to_string();
        let text = format!(
            "oh no\n    at add ({}?v=12:5:1)\n    at run ({}:9:1)",
            in_copy("main.js"),
            in_copy(copy.start_file())
        );
        let expected = format!("oh no\n    at add ({}/main.js:5:1)", mod_folder.display());
        assert_eq!(copy.names().use_original_names(&text), expected);
        assert_eq!(FileNames::default().use_original_names(&text), text);
    }

    #[test]
    fn importing_something_that_draws_is_found() {
        for (code, expected) in [
            ("import { View } from \"gpui-kit\";", Some((1, "gpui-kit"))),
            (
                "\nimport {\n  div\n} from 'gpui-kit';",
                Some((4, "gpui-kit")),
            ),
            ("await import(\"gpui-base\")", Some((1, "gpui-base"))),
            ("import \"gpui\";", Some((1, "gpui"))),
            ("// import { View } from \"gpui-kit\";", None),
            ("const name = \"gpui-kit\";", None),
            ("import { x } from \"./gpui-kit.js\";", None),
        ] {
            assert_eq!(find_import_that_draws(code), expected, "{code}");
        }
    }
}
