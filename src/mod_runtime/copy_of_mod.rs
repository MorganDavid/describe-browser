//! A mod runs from a copy of its folder, because something must hand its
//! functions their requests. gpui-shell has no way to call them from Rust, and
//! refuses files from outside a mod's folder. So the code that does that is put in
//! the copy. Errors must still name the mod's own files.

use super::ModuleInJavaScript;
use anyhow::{Context as _, Result, ensure};
use std::{
    fs::{self, DirBuilder},
    ops::Range,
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
const MODULES_OF_GPUI: [&str; 6] = [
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
        let name = format!("describe-browser-mods-{}", Uuid::now_v7());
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
    /// `may_draw`, importing something that draws is refused, such as `component_library`. If it
    /// imports that, the copy gets its files.
    pub fn make(
        mod_folder: &Path,
        entry_file: &str,
        start_code: &str,
        may_draw: bool,
        component_library: ModuleInJavaScript,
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
        let start_file = name_start_file(&id.to_string());
        let library_folder = format!("component-library-{id}");
        let copy = Self {
            names: FileNames(Some(Rc::new(CopiedFrom {
                folder_of_copies: format!("{}/", folder.parent().unwrap_or(&folder).display()),
                copy: folder.display().to_string(),
                original: mod_folder.display().to_string(),
                library_folder: library_folder.clone(),
                library_name: component_library.name,
            }))),
            folder,
            start_file,
        };
        let mut copying = Copying {
            original: mod_folder.canonicalize()?,
            copy: &copy.folder,
            shown_as: mod_folder,
            may_draw,
            component_library,
            library_folder: &library_folder,
            needs_library: false,
            files: 0,
        };
        copying.copy_folder(Path::new(""), 0)?;
        if copying.needs_library {
            let library_folder = copy.folder.join(&library_folder);
            fs::create_dir(&library_folder)?;
            for (name, code) in component_library.files {
                fs::write(library_folder.join(name), code)?;
            }
        }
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
    /// Has those of all mods. Ends with `/`.
    folder_of_copies: String,
    copy: String,
    original: String,
    library_folder: String,
    library_name: &'static str,
}

impl FileNames {
    pub fn use_original_names(&self, text: &str) -> String {
        let Some(copied_from) = &self.0 else {
            return text.into();
        };
        // The mod's author never wrote the start code, so it isn't in their stack. That can also
        // be the code of another mod, because the first one changes the popovers of all.
        let is_about_the_mod =
            |line: &&str| !(is_stack_line(line) && copied_from.is_in_start_code(line));
        let lines = text.lines().filter(is_about_the_mod);
        let lines: Vec<_> = lines.map(without_version_of_file).collect();
        let text = lines.join("\n");
        // The component library isn't in the mod's folder.
        let library = format!("{}/{}", copied_from.copy, copied_from.library_folder);
        text.replace(&library, copied_from.library_name)
            .replace(&copied_from.copy, &copied_from.original)
    }
}

impl CopiedFrom {
    fn is_in_start_code(&self, line: &str) -> bool {
        let after_folder = line.split_once(&self.folder_of_copies);
        let id_and_file = after_folder.and_then(|(_, rest)| rest.split_once('/'));
        id_and_file.is_some_and(|(id, file)| file.starts_with(&name_start_file(id)))
    }
}

fn name_start_file(id: &str) -> String {
    format!("start-{id}.js")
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
    component_library: ModuleInJavaScript,
    /// Where the copy has it.
    library_folder: &'a str,
    /// Whether any file imports it.
    needs_library: bool,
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
        let text = String::from_utf8_lossy(&code);
        let library = self.component_library.name;
        if !self.may_draw
            && let Some((line, module)) = find_import_that_draws(&text, library)
        {
            anyhow::bail!(
                "{}:{line}: a data mod can't import \"{module}\", because it never draws. \
                 Only a view mod can",
                shown.display()
            );
        }
        let imports = find_imports_of(library, &text);
        if imports.is_empty() {
            fs::write(self.copy.join(path), code)?;
            return Ok(());
        }
        // gpui-shell would look for a file with this name in the copy, because it knows no
        // modules in JavaScript. So the import leads to one.
        self.needs_library = true;
        let up = "../".repeat(path.components().count() - 1);
        let first_file = self.component_library.first_file;
        let leads_to = format!("./{up}{}/{first_file}", self.library_folder);
        let mut text = text.into_owned();
        for import in imports.into_iter().rev() {
            text.replace_range(import.name, &leads_to);
        }
        fs::write(self.copy.join(path), text)?;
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

/// Returns its line too.
fn find_import_that_draws<'a>(code: &str, component_library: &'a str) -> Option<(usize, &'a str)> {
    let modules = MODULES_OF_GPUI.into_iter().chain([component_library]);
    let imports = modules.flat_map(|module| {
        let imports = find_imports_of(module, code).into_iter();
        imports.map(move |import| (import.line, module))
    });
    imports.min_by_key(|(line, _)| *line)
}

struct Import {
    line: usize,
    /// Where the module's name is in the code, without its quotes.
    name: Range<usize>,
}

/// In the order of the code. This doesn't understand all of JavaScript, so it can miss one that
/// is written in an unusual way.
fn find_imports_of(module: &str, code: &str) -> Vec<Import> {
    let mut imports = Vec::new();
    let mut start_of_line = 0;
    for (index, line) in code.split_inclusive('\n').enumerate() {
        let trimmed = line.trim_start();
        let is_comment = ["//", "*", "/*"]
            .iter()
            .any(|sign| trimmed.starts_with(sign));
        for (at, _) in line.match_indices(module).filter(|_| !is_comment) {
            let (before, after) = (&line[..at], &line[at + module.len()..]);
            let quote = before.chars().next_back();
            let Some(quote @ ('"' | '\'')) = quote else {
                continue;
            };
            let before = before[..before.len() - 1].trim_end();
            let before = before.strip_suffix('(').unwrap_or(before).trim_end();
            let word = before
                .rsplit(|letter: char| !letter.is_alphanumeric())
                .next();
            if after.starts_with(quote) && matches!(word, Some("from" | "import")) {
                let start = start_of_line + at;
                imports.push(Import {
                    line: index + 1,
                    name: start..start + module.len(),
                });
            }
        }
        start_of_line += line.len();
    }
    imports
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::temporary_folder::TemporaryFolder;

    const START_CODE: &str = "import * as file from \"ENTRY_OF_THE_MOD\";";
    const LIBRARY: ModuleInJavaScript = ModuleInJavaScript {
        name: "core/library",
        first_file: "index.js",
        files: &[("index.js", "index"), ("button.js", "button")],
    };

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
        let make = || {
            CopyOfMod::make(
                &mod_folder,
                "src/main.js",
                START_CODE,
                false,
                LIBRARY,
                &copies,
            )
        };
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
        let copy =
            CopyOfMod::make(&mod_folder, "main.js", START_CODE, false, LIBRARY, &copies).unwrap();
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
            (
                "import a from \"core/library\"; import b from \"gpui\";",
                Some((1, "gpui")),
            ),
            ("import a from 'core/library';", Some((1, "core/library"))),
            ("// import { View } from \"gpui-kit\";", None),
            ("const name = \"gpui-kit\";", None),
            ("import { x } from \"./gpui-kit.js\";", None),
        ] {
            assert_eq!(
                find_import_that_draws(code, LIBRARY.name),
                expected,
                "{code}"
            );
        }
    }

    #[test]
    fn a_mod_gets_the_library_if_it_imports_it() {
        let folder = TemporaryFolder::new();
        let copies = FolderForCopies::new();
        let mod_folder = folder.path().join("mod");
        let make = |may_draw| {
            let entry = "main.js";
            CopyOfMod::make(&mod_folder, entry, START_CODE, may_draw, LIBRARY, &copies)
        };
        folder.write("mod/main.js", "const name = \"core/library\";");
        let copy = make(true).unwrap();
        let library = |copy: &CopyOfMod| {
            let files = fs::read_dir(copy.folder()).unwrap();
            let mut folders = files.map(|file| file.unwrap().path());
            folders.find(|path| path.is_dir() && path.join("button.js").exists())
        };
        assert_eq!(library(&copy), None);

        let code =
            "import { a } from \"core/library\"; // \"core/library\"\nimport('core/library')";
        folder.write("mod/main.js", code);
        folder.write("mod/rows/deep/row.js", code);
        let copy = make(true).unwrap();
        let library = library(&copy).unwrap();
        let name = library.file_name().unwrap().to_string_lossy();
        for (file, up) in [("main.js", "./"), ("rows/deep/row.js", "./../../")] {
            let expected = format!(
                "import {{ a }} from \"{up}{name}/index.js\"; // \"core/library\"\n\
                 import('{up}{name}/index.js')"
            );
            let copied = copy.folder().join(file);
            assert_eq!(fs::read_to_string(&copied).unwrap(), expected);
            let leads_to = copied
                .parent()
                .unwrap()
                .join(format!("{up}{name}/index.js"));
            assert_eq!(fs::read_to_string(leads_to).unwrap(), "index");
        }
        let error = format!("oh no\n    at a ({}/button.js?v=3:5:1)", library.display());
        assert_eq!(
            copy.names().use_original_names(&error),
            "oh no\n    at a (core/library/button.js:5:1)"
        );
        let error = make(false).err().unwrap().to_string();
        assert!(
            error.contains(":1: a data mod can't import \"core/library\""),
            "{error}"
        );
    }
}
