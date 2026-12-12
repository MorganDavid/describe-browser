//! Finds what is in your setup folder and what the app ships with: the folders
//! of a mod, and the text of `layout.json`. Yours come first. Nothing else knows
//! where they live, how `mod.json` is read, or about `--config`.

use anyhow::{Context as _, Result, bail};
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    ffi::OsString,
    fmt, fs,
    os::unix::fs::MetadataExt,
    path::{Component, Path, PathBuf},
};

/// Tells editors and agents how to check mods against the types beside it.
const EDITOR_SETTINGS: &str = r#"{
  "compilerOptions": {
    "target": "ES2022",
    "module": "ES2022",
    "moduleResolution": "bundler",
    "lib": ["ES2022"],
    "checkJs": true,
    "strict": true,
    "strictNullChecks": false,
    "noEmit": true
  },
  "include": ["types", "mods"]
}
"#;
const GIT_IGNORE: &str = "# change-browse writes these again at every start.\n\
                          /types/\n/jsconfig.json\n";

/// The files whose changes matter to a running mod.
const WATCHED_FILE_TYPES: [&str; 3] = ["js", "mjs", "json"];
/// Looking at a mod's files stops here, so that a link to some huge folder can't
/// slow the browser down.
const MOST_WATCHED_FILES: usize = 2000;
const DEEPEST_WATCHED_FOLDER: usize = 8;

/// Both folders are arranged the same way: `mods/` and `layout.json`.
#[derive(Clone)]
pub struct ModFinder {
    setup_folder: PathBuf,
    shipped_folder: PathBuf,
}

/// One copy of `layout.json`. Whether it makes sense hasn't been looked at.
#[derive(Clone, Debug, PartialEq)]
pub struct LayoutFile {
    pub path: PathBuf,
    /// Or why it can't be read.
    pub text: Result<String, String>,
}

/// What files looked like at one moment, without what is in them. If two of
/// these differ, something was saved in between.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FilesSeen {
    /// Every copy of `layout.json`.
    pub layout: FileStamps,
    /// Every copy of each mod that was asked about, by its ID.
    pub mods: BTreeMap<String, FileStamps>,
}

/// Can only be compared.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FileStamps(Vec<FileStamp>);

#[derive(Clone, Debug, PartialEq)]
struct FileStamp {
    path: PathBuf,
    /// When the file or its details last changed. Unlike the time it was
    /// modified, programs can't set this one back.
    changed_at: (i64, i64),
    size: u64,
    inode: u64,
}

/// A mod whose `mod.json` makes sense. Its code hasn't been looked at.
#[derive(Clone, Debug, PartialEq)]
pub struct FoundMod {
    /// Also the name of its folder.
    pub id: String,
    pub folder: PathBuf,
    /// Relative to `folder`.
    pub entry_file: String,
    /// The version of the core API it was written for.
    pub core_version: String,
}

/// Why a mod, or one copy of it, can't be used.
#[derive(Clone, Debug, PartialEq)]
pub struct ModFailure {
    pub mod_id: String,
    /// Names the file, and the line when it is known.
    pub message: String,
}

impl fmt::Display for ModFailure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: {}", self.mod_id, self.message)
    }
}

#[derive(Deserialize)]
struct ModDescriptionFile {
    r#type: String,
    entry: String,
    core: String,
}

impl ModFinder {
    pub fn new(setup_folder: PathBuf, shipped_folder: PathBuf) -> Self {
        Self {
            setup_folder,
            shipped_folder,
        }
    }

    /// Uses the setup folder named by `--config`, or else the usual one. The
    /// shipped files are in the app itself.
    pub fn from_command_line() -> Result<Self> {
        let arguments = std::env::args_os().skip(1);
        let setup_folder = choose_setup_folder(arguments, std::env::var_os("HOME"))?;
        let program = std::env::current_exe().context("could not find the app's own folder")?;
        let contents_folder = program.parent().and_then(Path::parent);
        let contents_folder = contents_folder.context("could not find the app's own folder")?;
        Ok(Self::new(setup_folder, contents_folder.join("Resources")))
    }

    /// Every copy of `layout.json`, in the order to try them. You may have none.
    pub fn read_layout_files(&self) -> Vec<LayoutFile> {
        let yours = self.setup_folder.join("layout.json");
        let shipped = self.shipped_folder.join("layout.json");
        // Checked without following links, so that a broken link is reported.
        let you_have_one = fs::symlink_metadata(&yours).is_ok();
        let paths = you_have_one.then_some(yours).into_iter().chain([shipped]);
        paths
            .map(|path| LayoutFile {
                text: fs::read_to_string(&path)
                    .map_err(|error| format!("could not be read: {error}")),
                path,
            })
            .collect()
    }

    /// Every copy of a mod, in the order to try them. A copy that can't be used
    /// keeps its place, so that the next one can be tried and the problem shown.
    /// The list is never empty.
    pub fn find_mod_folders(&self, mod_id: &str) -> Vec<Result<FoundMod, ModFailure>> {
        if !is_mod_name(mod_id) {
            return vec![Err(ModFailure {
                mod_id: mod_id.into(),
                message: "not a mod's name. It should be the name of a folder in \"mods\"".into(),
            })];
        }
        let folders_to_search = self.folders_with_mods();
        let mut copies: Vec<_> = folders_to_search
            .iter()
            .map(|folder| folder.join(mod_id))
            .filter(|mod_folder| mod_folder.is_dir())
            .map(|mod_folder| {
                read_mod_description(mod_id, &mod_folder).map_err(|error| ModFailure {
                    mod_id: mod_id.into(),
                    message: format!("{error:#}"),
                })
            })
            .collect();
        if copies.is_empty() {
            let [yours, shipped] = folders_to_search;
            copies.push(Err(ModFailure {
                mod_id: mod_id.into(),
                message: format!(
                    "not installed. It should be in {} or {}",
                    yours.display(),
                    shipped.display()
                ),
            }));
        }
        copies
    }

    /// Notes what the layout and these mods look like now, yours and the shipped
    /// ones. Look before reading them, so that a save in between isn't missed.
    pub fn look_at_files(&self, mod_ids: impl IntoIterator<Item = String>) -> FilesSeen {
        let mut seen = FilesSeen::default();
        for folder in [&self.setup_folder, &self.shipped_folder] {
            seen.layout.add_file(folder.join("layout.json"));
        }
        for mod_id in mod_ids {
            let mut stamps = FileStamps::default();
            if is_mod_name(&mod_id) {
                for folder in self.folders_with_mods() {
                    stamps.add_folder(&folder.join(&mod_id), 0);
                }
            }
            seen.mods.insert(mod_id, stamps);
        }
        seen
    }

    fn folders_with_mods(&self) -> [PathBuf; 2] {
        [&self.setup_folder, &self.shipped_folder].map(|folder| folder.join("mods"))
    }

    /// Puts type declarations, and the settings that make editors use them, in
    /// your setup folder. Replaces those from the last start.
    pub fn write_types_for_editors(&self, type_declarations: &str) -> Result<()> {
        let types_folder = self.setup_folder.join("types");
        fs::create_dir_all(&types_folder)
            .with_context(|| format!("could not create {}", types_folder.display()))?;
        write_file(&types_folder.join("core.d.ts"), type_declarations)?;
        write_file(&self.setup_folder.join("jsconfig.json"), EDITOR_SETTINGS)?;
        let git_ignore = self.setup_folder.join(".gitignore");
        if fs::symlink_metadata(&git_ignore).is_err() {
            write_file(&git_ignore, GIT_IGNORE)?;
        }
        Ok(())
    }
}

/// A layout can ask for any name, but not for a folder somewhere else.
fn is_mod_name(mod_id: &str) -> bool {
    let mut parts = Path::new(mod_id).components();
    matches!(
        (parts.next(), parts.next()),
        (Some(Component::Normal(name)), None) if name == mod_id
    )
}

impl FileStamps {
    fn add_file(&mut self, path: PathBuf) {
        // A file that isn't there is left out, which is a change too.
        if let Ok(details) = fs::metadata(&path) {
            self.0.push(FileStamp {
                path,
                changed_at: (details.ctime(), details.ctime_nsec()),
                size: details.len(),
                inode: details.ino(),
            });
        }
    }

    /// Follows links, because people link mods into their setup folder.
    fn add_folder(&mut self, folder: &Path, depth: usize) {
        let Ok(entries) = fs::read_dir(folder) else {
            return;
        };
        let mut paths: Vec<_> = entries.flatten().map(|entry| entry.path()).collect();
        paths.sort();
        for path in paths {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            if name.starts_with('.') || name == "node_modules" {
                continue;
            }
            let file_type = path.extension().unwrap_or_default().to_string_lossy();
            if path.is_dir() {
                if depth < DEEPEST_WATCHED_FOLDER {
                    self.add_folder(&path, depth + 1);
                }
            } else if WATCHED_FILE_TYPES.contains(&file_type.as_ref())
                && self.0.len() < MOST_WATCHED_FILES
            {
                self.add_file(path);
            }
        }
    }
}

fn write_file(path: &Path, contents: &str) -> Result<()> {
    fs::write(path, contents).with_context(|| format!("could not write {}", path.display()))
}

fn choose_setup_folder(
    arguments: impl IntoIterator<Item = OsString>,
    home_folder: Option<OsString>,
) -> Result<PathBuf> {
    let mut arguments = arguments.into_iter();
    let Some(argument) = arguments.next() else {
        let home_folder = home_folder.context("HOME is not set; use --config <folder>")?;
        return Ok(Path::new(&home_folder).join(".config/change-browse"));
    };
    let (true, Some(folder), None) = (argument == "--config", arguments.next(), arguments.next())
    else {
        bail!("usage: change-browse [--config <folder>]");
    };
    // Checked, because a misspelled name would otherwise look like an empty setup.
    let folder = PathBuf::from(folder);
    if !folder.is_dir() {
        bail!("--config: there is no folder at {}", folder.display());
    }
    std::path::absolute(&folder).context("--config")
}

fn read_mod_description(mod_id: &str, folder: &Path) -> Result<FoundMod> {
    let path = folder.join("mod.json");
    let text =
        fs::read_to_string(&path).with_context(|| format!("could not read {}", path.display()))?;
    let description: ModDescriptionFile =
        serde_json::from_str(&text).with_context(|| path.display().to_string())?;
    if description.r#type != "view" {
        bail!(
            "{}: \"type\" is \"{}\", but only \"view\" works so far",
            path.display(),
            description.r#type
        );
    }
    let is_inside_folder = Path::new(&description.entry)
        .components()
        .all(|part| matches!(part, Component::Normal(_)));
    if description.entry.is_empty() || !is_inside_folder {
        bail!(
            "{}: \"entry\" must be a file in the mod's own folder",
            path.display()
        );
    }
    Ok(FoundMod {
        id: mod_id.into(),
        folder: folder.into(),
        entry_file: description.entry,
        core_version: description.core,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::temporary_folder::TemporaryFolder;

    const GOOD: &str = r#"{ "type": "view", "entry": "main.js", "core": "1" }"#;

    fn finder_in(folder: &TemporaryFolder) -> ModFinder {
        ModFinder::new(folder.path().join("setup"), folder.path().join("shipped"))
    }

    #[test]
    fn your_copy_comes_before_the_shipped_one() {
        let folder = TemporaryFolder::new();
        folder.write("shipped/mods/tabs/mod.json", GOOD);
        let finder = finder_in(&folder);
        let shipped = FoundMod {
            id: "tabs".into(),
            folder: folder.path().join("shipped/mods/tabs"),
            entry_file: "main.js".into(),
            core_version: "1".into(),
        };
        assert_eq!(finder.find_mod_folders("tabs"), [Ok(shipped.clone())]);

        folder.write(
            "setup/mods/tabs/mod.json",
            r#"{ "type": "view", "entry": "src/mine.js", "core": "2", "version": "1.0.0" }"#,
        );
        let yours = FoundMod {
            id: "tabs".into(),
            folder: folder.path().join("setup/mods/tabs"),
            entry_file: "src/mine.js".into(),
            core_version: "2".into(),
        };
        assert_eq!(finder.find_mod_folders("tabs"), [Ok(yours), Ok(shipped)]);
    }

    #[test]
    fn a_copy_with_a_bad_description_is_reported_in_its_place() {
        let folder = TemporaryFolder::new();
        folder.write("shipped/mods/tabs/mod.json", GOOD);
        let finder = finder_in(&folder);
        for (description, expected) in [
            ("{", "line 1"),
            (r#"{ "type": "view", "core": "1" }"#, "`entry`"),
            (
                r#"{ "type": "data", "entry": "main.js", "core": "1" }"#,
                "\"data\"",
            ),
            (
                r#"{ "type": "view", "entry": "../other/main.js", "core": "1" }"#,
                "own folder",
            ),
        ] {
            folder.write("setup/mods/tabs/mod.json", description);
            let copies = finder.find_mod_folders("tabs");
            let failure = copies[0].as_ref().unwrap_err();
            assert_eq!(failure.mod_id, "tabs");
            assert!(failure.message.contains(expected), "{failure}");
            assert!(failure.message.contains("setup/mods/tabs/mod.json"));
            assert!(copies[1].is_ok());
        }
    }

    #[test]
    fn a_mod_that_is_nowhere_is_reported() {
        let folder = TemporaryFolder::new();
        let copies = finder_in(&folder).find_mod_folders("tabs");
        assert_eq!(copies.len(), 1);
        let failure = copies[0].as_ref().unwrap_err().to_string();
        assert!(failure.starts_with("tabs: not installed"), "{failure}");
    }

    #[test]
    fn a_mod_name_can_not_lead_to_another_folder() {
        let folder = TemporaryFolder::new();
        folder.write("shipped/other/mod.json", GOOD);
        folder.write("shipped/mods/mod.json", GOOD);
        folder.write("shipped/mods/tabs/mod.json", GOOD);
        let elsewhere = folder.path().join("shipped/other").display().to_string();
        for name in ["", ".", "..", "../other", "./tabs", "tabs/", &elsewhere] {
            let copies = finder_in(&folder).find_mod_folders(name);
            assert_eq!(copies.len(), 1);
            let failure = copies[0].as_ref().unwrap_err();
            assert!(failure.message.contains("not a mod's name"), "{failure}");
        }
    }

    #[test]
    fn your_layout_comes_before_the_shipped_one() {
        let folder = TemporaryFolder::new();
        folder.write("shipped/layout.json", "shipped");
        let finder = finder_in(&folder);
        let shipped = LayoutFile {
            path: folder.path().join("shipped/layout.json"),
            text: Ok("shipped".into()),
        };
        assert_eq!(finder.read_layout_files(), std::slice::from_ref(&shipped));

        folder.write("setup/layout.json", "not even JSON");
        let yours = LayoutFile {
            path: folder.path().join("setup/layout.json"),
            text: Ok("not even JSON".into()),
        };
        assert_eq!(finder.read_layout_files(), [yours, shipped]);
    }

    #[test]
    fn a_layout_that_can_not_be_read_keeps_its_place() {
        let folder = TemporaryFolder::new();
        // A folder with the file's name.
        folder.write("setup/layout.json/file", "");
        let files = finder_in(&folder).read_layout_files();
        assert_eq!(files.len(), 2);
        for file in files {
            assert!(file.text.unwrap_err().contains("could not be read"));
        }
    }

    #[test]
    fn looking_again_shows_what_was_saved() {
        let folder = TemporaryFolder::new();
        let finder = finder_in(&folder);
        folder.write("shipped/layout.json", "{}");
        folder.write("setup/mods/tabs/main.js", "one");
        folder.write("setup/mods/notes/main.js", "one");
        let look = || finder.look_at_files(["tabs".into(), "notes".into(), "../x".into()]);
        let first = look();
        assert_eq!(look(), first);

        // The same size, and as quickly as possible.
        folder.write("setup/mods/tabs/main.js", "two");
        let second = look();
        assert_ne!(second.mods["tabs"], first.mods["tabs"]);
        assert_eq!(second.mods["notes"], first.mods["notes"]);
        assert_eq!(second.layout, first.layout);

        folder.write("setup/mods/notes/parts/row.js", "");
        folder.write("setup/layout.json", "{}");
        let third = look();
        assert_ne!(third.mods["notes"], second.mods["notes"]);
        assert_ne!(third.layout, second.layout);

        // None of these change what a mod does.
        for file in [".main.js.swp", "README.md", "node_modules/x/index.js"] {
            folder.write(&format!("setup/mods/tabs/{file}"), "");
        }
        assert_eq!(look(), third);

        fs::remove_dir_all(folder.path().join("setup/mods/tabs")).unwrap();
        assert_eq!(look().mods["tabs"], FileStamps::default());
        assert_eq!(look().mods["../x"], FileStamps::default());
    }

    #[test]
    fn the_command_line_can_name_another_setup_folder() {
        let folder = TemporaryFolder::new();
        let other_setup = folder.path().as_os_str().to_owned();
        let choose = |arguments: &[&std::ffi::OsStr]| {
            let arguments = arguments.iter().map(|&argument| argument.to_owned());
            choose_setup_folder(arguments, Some("/Users/someone".into()))
        };
        assert_eq!(
            choose(&[]).unwrap(),
            Path::new("/Users/someone/.config/change-browse")
        );
        assert_eq!(
            choose(&["--config".as_ref(), &other_setup]).unwrap(),
            folder.path()
        );
        assert!(choose(&["--config".as_ref()]).is_err());
        assert!(choose(&["--other".as_ref(), &other_setup]).is_err());
        assert!(choose(&["--config".as_ref(), "/no/such/folder".as_ref()]).is_err());
    }

    #[test]
    fn types_are_replaced_at_every_start_but_your_git_ignore_is_kept() {
        let folder = TemporaryFolder::new();
        let finder = finder_in(&folder);
        finder.write_types_for_editors("old").unwrap();
        assert!(folder.read("setup/.gitignore").contains("/types/"));

        folder.write("setup/.gitignore", "mine");
        folder.write("setup/jsconfig.json", "out of date");
        finder.write_types_for_editors("new").unwrap();
        assert_eq!(folder.read("setup/types/core.d.ts"), "new");
        assert_eq!(folder.read("setup/jsconfig.json"), EDITOR_SETTINGS);
        assert_eq!(folder.read("setup/.gitignore"), "mine");
    }
}
