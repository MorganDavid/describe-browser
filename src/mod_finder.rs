//! Turns a mod's name into the folders to try, yours first. Nothing else knows
//! where mods live, how `mod.json` is read, or about `--config`.

use anyhow::{Context as _, Result, bail};
use serde::Deserialize;
use std::{
    ffi::OsString,
    fmt, fs,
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

pub struct ModFinder {
    setup_folder: PathBuf,
    shipped_mods_folder: PathBuf,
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
    pub fn new(setup_folder: PathBuf, shipped_mods_folder: PathBuf) -> Self {
        Self {
            setup_folder,
            shipped_mods_folder,
        }
    }

    /// Uses the setup folder named by `--config`, or else the usual one. The
    /// shipped mods are in the app itself.
    pub fn from_command_line() -> Result<Self> {
        let arguments = std::env::args_os().skip(1);
        let setup_folder = choose_setup_folder(arguments, std::env::var_os("HOME"))?;
        let program = std::env::current_exe().context("could not find the app's own folder")?;
        let contents_folder = program.parent().and_then(Path::parent);
        let contents_folder = contents_folder.context("could not find the app's own folder")?;
        Ok(Self::new(
            setup_folder,
            contents_folder.join("Resources/mods"),
        ))
    }

    /// Every copy of a mod, in the order to try them. A copy that can't be used
    /// keeps its place, so that the next one can be tried and the problem shown.
    /// The list is never empty.
    pub fn find_mod_folders(&self, mod_id: &str) -> Vec<Result<FoundMod, ModFailure>> {
        let folders_to_search = [
            self.setup_folder.join("mods"),
            self.shipped_mods_folder.clone(),
        ];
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
        folder.write("shipped/tabs/mod.json", GOOD);
        let finder = finder_in(&folder);
        let shipped = FoundMod {
            id: "tabs".into(),
            folder: folder.path().join("shipped/tabs"),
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
        folder.write("shipped/tabs/mod.json", GOOD);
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
