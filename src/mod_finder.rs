//! Finds what is in your setup folder and what the app ships with: the folders
//! of a mod, and the text of `layout.json`. Yours come first. Nothing else knows
//! where they live, or how `mod.json` is read.

use crate::permissions::Permission;
use anyhow::{Context as _, Result, bail};
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::OsString,
    fmt, fs,
    os::unix::fs::MetadataExt,
    path::{Component, Path, PathBuf},
};
use uuid::Uuid;

/// Tells editors and `check` how to check mods against the types beside it.
/// Plain JavaScript can't say what type `cx` or a caught `error` is, so
/// `noImplicitAny` and `useUnknownInCatchVariables` would complain about every mod.
/// `types` keeps out packages in folders above.
const EDITOR_SETTINGS: &str = r#"{
  "compilerOptions": {
    "target": "ES2022",
    "module": "ES2022",
    "moduleResolution": "bundler",
    "lib": ["ES2022"],
    "types": [],
    "checkJs": true,
    "strict": true,
    "noImplicitAny": false,
    "strictNullChecks": false,
    "useUnknownInCatchVariables": false,
    "noEmit": true
  },
  "include": ["types", "mods"]
}
"#;
const GIT_IGNORE: &str = "# change-browse writes these again at every start.\n\
                          /types/\n/jsconfig.json\n";

/// In your home folder.
const USUAL_SETUP_FOLDER: &str = ".config/change-browse";
/// The same as in macos/Info.plist. Your data is kept under this name, so changing it
/// loses everything.
const BUNDLE_ID: &str = "dev.changebrowse.browser";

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
    ignores_your_files: bool,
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

/// What `type` in a `mod.json` says.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ModKind {
    /// Draws something, in a panel in the layout.
    View,
    /// Owns data and never draws. It has no panel.
    Data,
}

/// A mod whose `mod.json` makes sense. Its code hasn't been looked at.
#[derive(Clone, Debug, PartialEq)]
pub struct FoundMod {
    /// Also the name of its folder.
    pub id: String,
    pub kind: ModKind,
    pub folder: PathBuf,
    /// Relative to `folder`.
    pub entry_file: String,
    /// The version of the core API it was written for.
    pub core_version: String,
    /// What it can't do unless you allow it.
    pub needs: Vec<Permission>,
    /// Which of those it may do. Empty until someone who knows fills it in.
    pub may: Vec<Permission>,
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
    r#type: ModKind,
    entry: String,
    core: String,
    #[serde(default)]
    needs: Vec<String>,
}

impl ModFinder {
    pub fn new(setup_folder: PathBuf, shipped_folder: PathBuf) -> Self {
        Self {
            setup_folder,
            shipped_folder,
            ignores_your_files: false,
        }
    }

    /// Finds only what is shipped, for when your mods are broken. Your files stay as
    /// they are, and your data is the same.
    pub fn ignoring_your_files(self) -> Self {
        Self {
            ignores_your_files: true,
            ..self
        }
    }

    pub fn ignores_your_files(&self) -> bool {
        self.ignores_your_files
    }

    /// Uses this setup folder, or else the usual one. The shipped files are in the
    /// app itself.
    pub fn for_setup_folder(setup_folder: Option<PathBuf>) -> Result<Self> {
        let setup_folder = choose_setup_folder(setup_folder, std::env::var_os("HOME"))?;
        let program = std::env::current_exe().context("could not find the app's own folder")?;
        let contents_folder = program.parent().and_then(Path::parent);
        let contents_folder = contents_folder.context("could not find the app's own folder")?;
        Ok(Self::new(setup_folder, contents_folder.join("Resources")))
    }

    pub fn setup_folder(&self) -> &Path {
        &self.setup_folder
    }

    /// Where this setup's data is saved. Each setup has its own, so that trying one
    /// out can't change your real tabs and bookmarks.
    pub fn data_folder(&self) -> Result<PathBuf> {
        let home_folder = std::env::var_os("HOME").context("HOME is not set")?;
        Ok(choose_data_folder(
            Path::new(&home_folder),
            &self.setup_folder,
        ))
    }

    /// Where the checker for types is, if the app came with it.
    pub fn typescript_folder(&self) -> PathBuf {
        self.shipped_folder.join("typescript")
    }

    /// Every copy of `layout.json`, in the order to try them. You may have none.
    pub fn read_layout_files(&self) -> Vec<LayoutFile> {
        let yours = self.setup_folder.join("layout.json");
        let shipped = self.shipped_folder.join("layout.json");
        // Checked without following links, so that a broken link is reported.
        let you_have_one = !self.ignores_your_files && fs::symlink_metadata(&yours).is_ok();
        let paths = you_have_one.then_some(yours).into_iter().chain([shipped]);
        paths
            .map(|path| LayoutFile {
                text: fs::read_to_string(&path)
                    .map_err(|error| format!("could not be read: {error}")),
                path,
            })
            .collect()
    }

    /// The ID of every installed mod, yours and the shipped ones, whether or not it
    /// can be used.
    pub fn list_mods(&self) -> BTreeSet<String> {
        let folders = self.folders_with_mods().into_iter();
        // A folder that isn't there has no mods in it.
        let entries = folders.filter_map(|folder| fs::read_dir(folder).ok());
        entries
            .flat_map(|entries| entries.flatten())
            .filter(|entry| entry.path().join("mod.json").is_file())
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|name| !name.starts_with('.'))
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
                self.read_mod_description(mod_id, &mod_folder)
                    .map_err(|error| ModFailure {
                        mod_id: mod_id.into(),
                        message: format!("{error:#}"),
                    })
            })
            .collect();
        if copies.is_empty() {
            let folders = folders_to_search.iter();
            let folders: Vec<_> = folders.map(|it| it.display().to_string()).collect();
            copies.push(Err(ModFailure {
                mod_id: mod_id.into(),
                message: format!("not installed. It should be in {}", folders.join(" or ")),
            }));
        }
        copies
    }

    fn read_mod_description(&self, mod_id: &str, folder: &Path) -> Result<FoundMod> {
        let mut found_mod = read_mod_description(mod_id, folder)?;
        for need in &found_mod.needs {
            if let Permission::Files(wanted) = need
                && overlap(wanted, &self.setup_folder)
            {
                // It could give itself, or another mod, whatever it likes.
                bail!(
                    "{}: no mod can get the folder that your mods are in, but \"needs\" has {}",
                    folder.join("mod.json").display(),
                    wanted.display()
                );
            }
        }
        // One name is enough, and the question stays short.
        found_mod.needs.sort();
        found_mod.needs.dedup();
        Ok(found_mod)
    }

    /// Whether this folder of a mod is yours, and not shipped.
    pub fn is_in_your_folder(&self, mod_folder: &Path) -> bool {
        mod_folder.starts_with(&self.setup_folder)
    }

    /// The shipped copy of a mod that you have a copy of too, or `None` if there
    /// aren't both. For when yours loads, but doesn't work.
    pub fn find_shipped_copy_behind_yours(
        &self,
        mod_id: &str,
    ) -> Option<Result<FoundMod, ModFailure>> {
        let mut copies = self.find_mod_folders(mod_id);
        // At most one in each folder, yours first.
        (copies.len() == self.folders_with_mods().len() && copies.len() > 1)
            .then(|| copies.pop())
            .flatten()
    }

    /// Notes what the layout and these mods look like now, yours and the shipped
    /// ones. Look before reading them, so that a save in between isn't missed.
    pub fn look_at_files(&self, mod_ids: impl IntoIterator<Item = String>) -> FilesSeen {
        let mut seen = FilesSeen::default();
        for folder in self.folders_to_search() {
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

    /// Yours first.
    fn folders_to_search(&self) -> Vec<&Path> {
        let yours = (!self.ignores_your_files).then_some(&*self.setup_folder);
        yours.into_iter().chain([&*self.shipped_folder]).collect()
    }

    fn folders_with_mods(&self) -> Vec<PathBuf> {
        let folders = self.folders_to_search().into_iter();
        folders.map(|folder| folder.join("mods")).collect()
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

    /// Lists the installed data mods for editors and `check`, so that they know what
    /// each one offers. Call this again when one was added, removed or moved.
    pub fn write_types_of_data_mods(&self) -> Result<()> {
        let file = self.setup_folder.join("types/data-mods.d.ts");
        // Also yours while they are ignored, because `check` still looks at those.
        let all = Self {
            ignores_your_files: false,
            ..self.clone()
        };
        let types = all.describe_data_mods();
        // Editors look again at whatever is written.
        if fs::read_to_string(&file).is_ok_and(|written| written == types) {
            return Ok(());
        }
        write_file(&file, &types)
    }

    fn describe_data_mods(&self) -> String {
        let mut types = String::from(
            "// Written by change-browse. Every installed data mod, and what it offers.\n\
             import \"core/data\";\n\
             declare module \"core/data\" {\n  interface InstalledDataMods {\n",
        );
        for mod_id in self.list_mods() {
            let copies = self.find_mod_folders(&mod_id).into_iter().flatten();
            let Some(found_mod) = copies.into_iter().next() else {
                continue;
            };
            if found_mod.kind != ModKind::Data {
                continue;
            }
            let entry = found_mod.folder.join(&found_mod.entry_file);
            // Yours relative, so that the folder can be moved.
            let entry = match entry.strip_prefix(&self.setup_folder) {
                Ok(entry) => Path::new("..").join(entry),
                Err(_) => entry,
            };
            // A JSON string is a TypeScript string too.
            let quote = |text: &str| serde_json::Value::from(text).to_string();
            types.push_str(&format!(
                "    {}: typeof import({}).default;\n",
                quote(&mod_id),
                quote(&entry.to_string_lossy())
            ));
        }
        types.push_str("  }\n}\n");
        types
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

fn choose_setup_folder(chosen: Option<PathBuf>, home_folder: Option<OsString>) -> Result<PathBuf> {
    let Some(folder) = chosen else {
        let home_folder = home_folder.context("HOME is not set; use --config <folder>")?;
        return Ok(Path::new(&home_folder).join(USUAL_SETUP_FOLDER));
    };
    // Checked, because a misspelled name would otherwise look like an empty setup.
    if !folder.is_dir() {
        bail!("--config: there is no folder at {}", folder.display());
    }
    std::path::absolute(&folder).context("--config")
}

fn choose_data_folder(home_folder: &Path, setup_folder: &Path) -> PathBuf {
    let app = home_folder
        .join("Library/Application Support")
        .join(BUNDLE_ID);
    match identify_setup(home_folder, setup_folder) {
        None => app,
        Some(id) => {
            // The name is only for people who look there.
            let name = setup_folder.file_name().unwrap_or_default();
            app.join("other-setups")
                .join(format!("{}-{id}", name.to_string_lossy()))
        }
    }
}

/// `None` for the usual setup folder. Any other has an ID that stays the same for as
/// long as it isn't moved, however its path is written.
fn identify_setup(home_folder: &Path, setup_folder: &Path) -> Option<Uuid> {
    let resolve = |folder: &Path| fs::canonicalize(folder).unwrap_or_else(|_| folder.into());
    let setup_folder = resolve(setup_folder);
    let is_usual = setup_folder == resolve(&home_folder.join(USUAL_SETUP_FOLDER));
    let path = setup_folder.as_os_str().as_encoded_bytes();
    (!is_usual).then(|| Uuid::new_v5(&Uuid::NAMESPACE_URL, path))
}

/// Whether one of these is in the other, also through links.
fn overlap(one: &Path, other: &Path) -> bool {
    let resolve = |folder: &Path| fs::canonicalize(folder).unwrap_or_else(|_| folder.into());
    let (one, other) = (resolve(one), resolve(other));
    one.starts_with(&other) || other.starts_with(&one)
}

fn read_mod_description(mod_id: &str, folder: &Path) -> Result<FoundMod> {
    let path = folder.join("mod.json");
    let text =
        fs::read_to_string(&path).with_context(|| format!("could not read {}", path.display()))?;
    let description: ModDescriptionFile =
        serde_json::from_str(&text).with_context(|| path.display().to_string())?;
    let is_inside_folder = Path::new(&description.entry)
        .components()
        .all(|part| matches!(part, Component::Normal(_)));
    if description.entry.is_empty() || !is_inside_folder {
        bail!(
            "{}: \"entry\" must be a file in the mod's own folder",
            path.display()
        );
    }
    let home_folder = std::env::var_os("HOME").unwrap_or_default();
    let needs = description.needs.iter();
    let needs: Result<Vec<_>> = needs
        .map(|need| Permission::understand(need, Path::new(&home_folder)))
        .collect();
    let needs = needs.with_context(|| format!("{}: \"needs\"", path.display()))?;
    Ok(FoundMod {
        needs,
        may: Vec::new(),
        id: mod_id.into(),
        kind: description.r#type,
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
    fn a_mod_says_what_it_needs() {
        let folder = TemporaryFolder::new();
        let setup = folder.path().join("setup");
        for (needs, expected) in [
            (r#"["notifications", "network:a.b", "network:A.B"]"#, Ok(2)),
            (
                r#"["everything"]"#,
                Err("\"everything\" isn't something a mod can need"),
            ),
            (
                &format!(r#"["files:{}"]"#, setup.display()),
                Err("the folder that your mods are in"),
            ),
            (
                &format!(r#"["files:{}/mods"]"#, setup.display()),
                Err("the folder that your mods are in"),
            ),
            (
                &format!(r#"["files:{}"]"#, folder.path().display()),
                Err("the folder that your mods are in"),
            ),
        ] {
            let description = format!(
                r#"{{ "type": "view", "entry": "main.js", "core": "1", "needs": {needs} }}"#
            );
            folder.write("setup/mods/needy/mod.json", &description);
            let found = finder_in(&folder).find_mod_folders("needy").remove(0);
            match (found, expected) {
                (Ok(found), Ok(count)) => assert_eq!(found.needs.len(), count),
                (Err(failure), Err(text)) => {
                    assert!(failure.message.contains(text), "{failure}");
                    assert!(failure.message.contains("mod.json"), "{failure}");
                }
                (found, _) => panic!("{needs}: {found:?}"),
            }
        }
    }

    #[test]
    fn your_copy_comes_before_the_shipped_one() {
        let folder = TemporaryFolder::new();
        folder.write("shipped/mods/tabs/mod.json", GOOD);
        let finder = finder_in(&folder);
        let shipped = FoundMod {
            id: "tabs".into(),
            kind: ModKind::View,
            folder: folder.path().join("shipped/mods/tabs"),
            entry_file: "main.js".into(),
            core_version: "1".into(),
            needs: Vec::new(),
            may: Vec::new(),
        };
        assert_eq!(finder.find_mod_folders("tabs"), [Ok(shipped.clone())]);

        folder.write(
            "setup/mods/tabs/mod.json",
            r#"{ "type": "view", "entry": "src/mine.js", "core": "2", "version": "1.0.0" }"#,
        );
        let yours = FoundMod {
            id: "tabs".into(),
            kind: ModKind::View,
            folder: folder.path().join("setup/mods/tabs"),
            entry_file: "src/mine.js".into(),
            core_version: "2".into(),
            needs: Vec::new(),
            may: Vec::new(),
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
                r#"{ "type": "theme", "entry": "main.js", "core": "1" }"#,
                "unknown variant `theme`, expected `view` or `data`",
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
    fn every_installed_mod_is_listed_once_and_says_its_kind() {
        let folder = TemporaryFolder::new();
        let finder = finder_in(&folder);
        assert!(finder.list_mods().is_empty());

        folder.write("shipped/mods/tabs/mod.json", GOOD);
        folder.write("setup/mods/tabs/mod.json", GOOD);
        let data = GOOD.replace("view", "data");
        folder.write("setup/mods/bookmarks/mod.json", &data);
        // It may be a data mod, so whoever asks must be able to say what is wrong.
        folder.write("setup/mods/broken/mod.json", "{");
        for not_a_mod in ["notes/main.js", ".hidden/mod.json", "file"] {
            folder.write(&format!("setup/mods/{not_a_mod}"), GOOD);
        }
        let listed: Vec<_> = finder.list_mods().into_iter().collect();
        assert_eq!(listed, ["bookmarks", "broken", "tabs"]);
        let kind = |mod_id| finder.find_mod_folders(mod_id)[0].as_ref().unwrap().kind;
        assert_eq!(kind("bookmarks"), ModKind::Data);
        assert_eq!(kind("tabs"), ModKind::View);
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
    fn the_setup_folder_can_be_another_one_that_exists() {
        let folder = TemporaryFolder::new();
        let choose = |chosen| choose_setup_folder(chosen, Some("/Users/someone".into()));
        assert_eq!(
            choose(None).unwrap(),
            Path::new("/Users/someone/.config/change-browse")
        );
        assert_eq!(choose(Some(folder.path().into())).unwrap(), folder.path());
        assert!(choose(Some("/no/such/folder".into())).is_err());
    }

    #[test]
    fn every_setup_has_data_of_its_own() {
        let folder = TemporaryFolder::new();
        for path in [".config/change-browse/x", "other/x"] {
            folder.write(path, "");
        }
        let home = folder.path();
        let choose = |setup: &str| choose_data_folder(home, &home.join(setup));
        let usual = home.join("Library/Application Support/dev.changebrowse.browser");
        assert_eq!(choose(".config/change-browse"), usual);
        assert_eq!(choose("other/../.config/change-browse/"), usual);
        let other = choose("other");
        assert!(other.starts_with(usual.join("other-setups")));
        let name = other.file_name().unwrap().to_string_lossy();
        assert!(name.starts_with("other-"), "{name}");
        assert_eq!(choose(".config/../other"), other);

        let plist = include_str!("../macos/Info.plist");
        assert!(plist.contains(&format!("<string>{BUNDLE_ID}</string>")));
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

    #[test]
    fn the_types_list_the_copy_of_each_data_mod_that_would_run() {
        let folder = TemporaryFolder::new();
        let finder = finder_in(&folder);
        finder.write_types_for_editors("").unwrap();
        let describe =
            |kind: &str| format!(r#"{{"type": "{kind}", "entry": "main.js", "core": "1"}}"#);
        folder.write("setup/mods/yours/mod.json", &describe("data"));
        folder.write("setup/mods/panel/mod.json", &describe("view"));
        folder.write("setup/mods/broken/mod.json", "{");
        folder.write("shipped/mods/broken/mod.json", &describe("data"));
        finder.write_types_of_data_mods().unwrap();
        let types = folder.read("setup/types/data-mods.d.ts");
        let shipped = folder.path().join("shipped/mods/broken/main.js");
        let shipped = format!(
            r#""broken": typeof import("{}").default;"#,
            shipped.display()
        );
        assert!(types.contains(&shipped), "{types}");
        let yours = r#""yours": typeof import("../mods/yours/main.js").default;"#;
        assert!(types.contains(yours), "{types}");
        assert!(!types.contains("panel"), "{types}");
    }
}
