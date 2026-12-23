//! Finds what is in your setup folder and what the app ships with: the folders
//! of a mod, and the text of `layout.json`, `shortcuts.json`, `settings.json` and themes. Yours
//! come first. Nothing else knows where they live, or how `mod.json` is read.

mod reference_folder;

use anyhow::{Context as _, Result, bail};
use reference_folder::{ReferenceFolder, remove_old_types};
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::OsString,
    fmt, fs,
    os::unix::fs::MetadataExt,
    path::{Component, Path, PathBuf},
};
use uuid::Uuid;

/// Tells editors and `check` how to check mods against the types in `reference/`.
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
    "noEmit": true,
    "paths": { "core/component-library": ["./reference/component-library/index.js"] }
  },
  "include": ["reference/api", "mods"]
}
"#;
const GIT_IGNORE: &str = "# change-browse writes these again at every start.\n\
                          /jsconfig.json\n/AGENTS.md\n/CLAUDE.md\n/SKILL.md\n";

/// Inside the program, so that the guide is always about this version of it.
const MOD_WRITING_SKILL: &str = include_str!("../.claude/skills/change-mod-writing/SKILL.md");
/// The index of everything that an agent should or can read.
const INSTRUCTIONS_FOR_AGENTS: &str = include_str!("mod_finder/index_for_agents.md");
/// Claude Code reads this file, and not `AGENTS.md`.
const INSTRUCTIONS_FOR_CLAUDE: &str = "@AGENTS.md\n@AGENTS.user.md\n";
/// Only a start. The file is the user's.
const PLACE_FOR_INSTRUCTIONS_OF_THE_USER: &str = "\
<!-- Optional. Write your own instructions for agents here. change-browse never changes this file. -->
";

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
/// Site mods may have many more files, and all of them matter.
const MOST_WATCHED_FILES_OF_A_SITE_MOD: usize = 10_000;
const DEEPEST_WATCHED_FOLDER: usize = 8;

/// The browser's own actions start with this, such as in `shortcuts.json`. So no mod can
/// have it as its name.
pub const NAME_OF_THE_BROWSER: &str = "browser";

/// Both folders are arranged the same way: `mods/`, `themes/`, `layout.json` and
/// `shortcuts.json`. Only yours can have a `settings.json`.
#[derive(Clone)]
pub struct ModFinder {
    setup_folder: PathBuf,
    shipped_folder: PathBuf,
    ignores_your_files: bool,
}

/// Such as one copy of `layout.json`. Whether it makes sense hasn't been looked at.
#[derive(Clone, Debug, PartialEq)]
pub struct TextFile {
    pub path: PathBuf,
    /// Or why it can't be read.
    pub text: Result<String, String>,
}

/// What says how the window is coloured.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ThemeFiles {
    /// Your `settings.json`, if you have one.
    pub settings: Option<TextFile>,
    /// Every copy of each theme, by its name, in the order to try them.
    pub themes: BTreeMap<String, Vec<TextFile>>,
}

/// Both matter, because yours only says what is different.
#[derive(Clone, Debug, PartialEq)]
pub struct ShortcutFiles {
    /// Your `shortcuts.json`, if you have one.
    pub yours: Option<TextFile>,
    pub shipped: TextFile,
}

/// What files looked like at one moment, without what is in them. If two of
/// these differ, something was saved in between.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FilesSeen {
    /// Every copy of `layout.json`.
    pub layout: FileStamps,
    /// Every copy of `shortcuts.json`.
    pub shortcuts: FileStamps,
    /// `settings.json`, and every copy of every theme.
    pub themes: FileStamps,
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
    /// Changes websites. A web extension, which the web engine runs. It has no panel.
    Site,
}

/// A mod whose `mod.json` makes sense. Its code hasn't been looked at.
#[derive(Clone, Debug, PartialEq)]
pub struct FoundMod {
    /// Also the name of its folder.
    pub id: String,
    /// What it is called in lists, if its `mod.json` says so.
    pub title: Option<String>,
    /// What it does, for people, if its `mod.json` says so.
    pub description: Option<String>,
    pub kind: ModKind,
    pub folder: PathBuf,
    /// What our JavaScript engine runs. `None` for a site mod, which has a
    /// [`MANIFEST_OF_SITE_MODS`] instead.
    pub code: Option<ModCode>,
    /// What a site mod asks for, as it is written. Nobody has looked at whether that
    /// makes sense. Other mods have none yet.
    pub permissions: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ModCode {
    /// Relative to the mod's folder.
    pub entry_file: String,
    /// The version of the core API it was written for.
    pub core_version: String,
}

/// Every web extension has this file, and no other mod does.
pub const MANIFEST_OF_SITE_MODS: &str = "manifest.json";

/// A mod that is there, for a list of them. It may not work.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstalledMod {
    pub id: String,
    /// The name of its folder if its `mod.json` has none.
    pub title: String,
    /// Empty if its `mod.json` has none.
    pub description: String,
    /// `None` if no copy has a `mod.json` that makes sense.
    pub kind: Option<ModKind>,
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
    title: Option<String>,
    description: Option<String>,
    r#type: ModKind,
    entry: Option<String>,
    core: Option<String>,
    #[serde(default)]
    permissions: serde_json::Value,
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

    /// Different for each setup, and always the same for one, like its data folder.
    pub fn id_of_setup(&self) -> Result<Uuid> {
        let home_folder = std::env::var_os("HOME").context("HOME is not set")?;
        let id = identify_setup(Path::new(&home_folder), &self.setup_folder);
        Ok(id.unwrap_or_else(|| Uuid::new_v5(&Uuid::NAMESPACE_URL, BUNDLE_ID.as_bytes())))
    }

    /// The mods, themes and settings that come with the app.
    pub fn shipped_folder(&self) -> &Path {
        &self.shipped_folder
    }

    /// Where the checker for types is, if the app came with it.
    pub fn typescript_folder(&self) -> PathBuf {
        self.shipped_folder.join("typescript")
    }

    /// Every copy of `layout.json`, in the order to try them. You may have none.
    pub fn read_layout_files(&self) -> Vec<TextFile> {
        let shipped = read_text_file(self.shipped_folder.join("layout.json"));
        let yours = self.read_your_file("layout.json").into_iter();
        yours.chain([shipped]).collect()
    }

    pub fn read_shortcut_files(&self) -> ShortcutFiles {
        ShortcutFiles {
            yours: self.read_your_file("shortcuts.json"),
            shipped: read_text_file(self.shipped_folder.join("shortcuts.json")),
        }
    }

    /// `None` if you have none, or if yours are ignored.
    fn read_your_file(&self, name: &str) -> Option<TextFile> {
        let path = self.setup_folder.join(name);
        // Checked without following links, so that a broken link is reported.
        let you_have_one = !self.ignores_your_files && fs::symlink_metadata(&path).is_ok();
        you_have_one.then(|| read_text_file(path))
    }

    /// `None` if you don't have one.
    pub fn read_settings_file(&self) -> Option<TextFile> {
        self.read_your_file("settings.json")
    }

    /// Your `settings.json`, and every theme, yours and the shipped ones.
    pub fn read_theme_files(&self) -> ThemeFiles {
        let mut themes: BTreeMap<_, Vec<_>> = BTreeMap::new();
        for folder in self.folders_to_search() {
            let entries = fs::read_dir(folder.join("themes")).into_iter().flatten();
            for path in entries.flatten().map(|entry| entry.path()) {
                if path
                    .extension()
                    .is_some_and(|extension| extension == "json")
                    && let Some(name) = path.file_stem().and_then(|name| name.to_str())
                {
                    let copies = themes.entry(name.to_string()).or_default();
                    copies.push(read_text_file(path));
                }
            }
        }
        ThemeFiles {
            settings: self.read_settings_file(),
            themes,
        }
    }

    /// Whether a folder of this mod looks like a site mod, even if its `mod.json` can't
    /// be understood.
    pub fn looks_like_a_site_mod(&self, mod_id: &str) -> bool {
        is_mod_name(mod_id)
            && self
                .folders_with_mods()
                .iter()
                .any(|folder| is_site_mod_folder(&folder.join(mod_id)))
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

    /// What to call each installed mod, and what it does, in the order of their IDs. From
    /// the first copy whose `mod.json` makes sense, even if its code doesn't work.
    pub fn describe_installed_mods(&self) -> Vec<InstalledMod> {
        let describe = |id: String| {
            let mut copies = self.find_mod_folders(&id).into_iter().flatten();
            let found_mod = copies.next();
            let kind = found_mod.as_ref().map(|found_mod| found_mod.kind);
            let (title, description) = found_mod
                .map(|found_mod| (found_mod.title, found_mod.description))
                .unwrap_or_default();
            InstalledMod {
                title: title.unwrap_or_else(|| id.clone()),
                description: description.unwrap_or_default(),
                kind,
                id,
            }
        };
        self.list_mods().into_iter().map(describe).collect()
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
        if mod_id == NAME_OF_THE_BROWSER {
            return vec![Err(ModFailure {
                mod_id: mod_id.into(),
                message: format!(
                    "no mod can be called \"{mod_id}\", because the browser's own actions start \
                     with that. Give its folder another name"
                ),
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
            let folders = folders_to_search.iter();
            let folders: Vec<_> = folders.map(|it| it.display().to_string()).collect();
            copies.push(Err(ModFailure {
                mod_id: mod_id.into(),
                message: format!("not installed. It should be in {}", folders.join(" or ")),
            }));
        }
        copies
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

    /// Notes what the layout, the shortcuts, the themes and these mods look like now, yours and the shipped
    /// ones. Look before reading them, so that a save in between isn't missed. A shipped
    /// site mod can have a thousand files, which don't change while the app runs, so this
    /// only looks at two of them.
    pub fn look_at_files(&self, mod_ids: impl IntoIterator<Item = String>) -> FilesSeen {
        let mut seen = FilesSeen::default();
        for folder in self.folders_to_search() {
            seen.layout.add_file(folder.join("layout.json"));
            seen.shortcuts.add_file(folder.join("shortcuts.json"));
            seen.themes.add_folder(&folder.join("themes"), 0);
        }
        if !self.ignores_your_files {
            seen.themes
                .add_file(self.setup_folder.join("settings.json"));
        }
        for mod_id in mod_ids {
            let mut stamps = FileStamps::default();
            if is_mod_name(&mod_id) {
                for folder in self.folders_with_mods() {
                    let mod_folder = folder.join(&mod_id);
                    if !is_site_mod_folder(&mod_folder) {
                        stamps.add_folder(&mod_folder, 0);
                    } else if self.is_in_your_folder(&mod_folder) {
                        stamps.add_every_file_in(&mod_folder);
                    } else {
                        stamps.add_file(mod_folder.join("mod.json"));
                        stamps.add_file(mod_folder.join(MANIFEST_OF_SITE_MODS));
                    }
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

    /// Writes `reference/` in your setup folder, for agents, editors and `check`, and the
    /// settings that make editors use the types in it. Replaces those from the last start.
    /// Also puts the shipped layout in your folder, unless you have one of your own.
    /// Each file of `types` and `component_library` has a name and its text.
    pub fn write_reference_folder(
        &self,
        types: &[(String, String)],
        component_library: &[(&str, &str)],
    ) -> Result<()> {
        fs::create_dir_all(&self.setup_folder)
            .with_context(|| format!("could not create {}", self.setup_folder.display()))?;
        // First, because it looks at the default layout from the last start.
        self.put_shipped_layout_in_your_folder()?;
        self.reference_folder()
            .write(types, component_library, &self.shipped_folder)?;
        remove_old_types(&self.setup_folder);
        write_file_if_different(
            &self.setup_folder.join("jsconfig.json"),
            &self.describe_settings_for_editors()?,
        )?;
        let git_ignore = self.setup_folder.join(".gitignore");
        if fs::symlink_metadata(&git_ignore).is_err() {
            write_file(&git_ignore, GIT_IGNORE)?;
        }
        Ok(())
    }

    /// So that there is a whole layout to edit. One that you never changed follows the shipped
    /// one, or you would miss the panels of later versions. One that you changed stays.
    fn put_shipped_layout_in_your_folder(&self) -> Result<()> {
        let Ok(shipped) = fs::read_to_string(self.shipped_folder.join("layout.json")) else {
            return Ok(()); // Reported by whoever needs it.
        };
        let yours = self.setup_folder.join("layout.json");
        // Checked without following links, so that a broken link stays.
        let you_have_one = fs::symlink_metadata(&yours).is_ok();
        let default_from_last_start = self.reference_folder().default_layout();
        let is_unchanged = || match (
            fs::read_to_string(&yours),
            fs::read_to_string(default_from_last_start),
        ) {
            (Ok(yours), Ok(default)) => yours == default,
            _ => false,
        };
        if you_have_one && !is_unchanged() {
            return Ok(());
        }
        write_file_if_different(&yours, &shipped)
    }

    fn reference_folder(&self) -> ReferenceFolder {
        ReferenceFolder::in_setup_folder(&self.setup_folder)
    }

    /// Puts the guide to writing mods in your setup folder, so that an agent started there
    /// knows what to do. Always replaces what is there, except the user's own instructions.
    pub fn write_guide_for_agents(&self) -> Result<()> {
        fs::create_dir_all(&self.setup_folder)
            .with_context(|| format!("could not create {}", self.setup_folder.display()))?;
        for (name, contents) in [
            ("SKILL.md", MOD_WRITING_SKILL),
            ("CLAUDE.md", INSTRUCTIONS_FOR_CLAUDE),
            // After CLAUDE.md, which may be a link to this file.
            ("AGENTS.md", INSTRUCTIONS_FOR_AGENTS),
        ] {
            write_file_if_different(&self.setup_folder.join(name), contents)?;
        }
        let instructions_of_the_user = self.setup_folder.join("AGENTS.user.md");
        if fs::symlink_metadata(&instructions_of_the_user).is_err() {
            write_file(
                &instructions_of_the_user,
                PLACE_FOR_INSTRUCTIONS_OF_THE_USER,
            )?;
        }
        Ok(())
    }

    /// Tells editors and `check` which mods there are: what each data mod and view mod
    /// offers, and which are site mods, whose code runs in websites and not with our types. Call this
    /// again when a mod was added, removed or moved.
    pub fn describe_installed_mods_for_editors(&self) -> Result<()> {
        // Also yours while they are ignored, because `check` still looks at those.
        let all = Self {
            ignores_your_files: false,
            ..self.clone()
        };
        let api = self.reference_folder().api();
        write_file_if_different(&api.join("data-mods.d.ts"), &all.describe_data_mods())?;
        write_file_if_different(&api.join("actions.d.ts"), &all.describe_actions())?;
        write_file_if_different(
            &self.setup_folder.join("jsconfig.json"),
            &all.describe_settings_for_editors()?,
        )
    }

    fn describe_settings_for_editors(&self) -> Result<String> {
        let mut settings: serde_json::Value = serde_json::from_str(EDITOR_SETTINGS)?;
        let site_mods = self.list_mods().into_iter();
        let site_mods = site_mods.filter(|mod_id| self.looks_like_a_site_mod(mod_id));
        let folders: Vec<_> = site_mods.map(|mod_id| format!("mods/{mod_id}")).collect();
        settings["exclude"] = folders.into();
        Ok(format!("{settings:#}\n"))
    }

    fn describe_data_mods(&self) -> String {
        let mut types = String::from(
            "// Written by change-browse. Every installed data mod, and what it offers.\n\
             import \"core/data\";\n\
             declare module \"core/data\" {\n  interface InstalledDataMods {\n",
        );
        for (mod_id, kind, code) in self.list_code_for_editors() {
            if kind == ModKind::Data {
                types.push_str(&format!("    {mod_id}: {code};\n"));
            }
        }
        types.push_str("  }\n}\n");
        types
    }

    fn describe_actions(&self) -> String {
        let mut types = String::from(
            "// Written by change-browse. What every installed mod can do when asked.\n\
             import \"core/actions\";\n\
             declare module \"core/actions\" {\n  interface ActionsOfInstalledMods {\n",
        );
        for (mod_id, kind, code) in self.list_code_for_editors() {
            let actions = match kind {
                ModKind::Data => "ActionsOfDataMod",
                ModKind::View => "ActionsOfViewMod",
                ModKind::Site => continue,
            };
            types.push_str(&format!("    {mod_id}: {actions}<{code}>;\n"));
        }
        types.push_str("  }\n}\n");
        types
    }

    /// The ID of each mod whose code we can describe, its kind, and the type of what that
    /// code exports. The first and the last are ready for TypeScript.
    fn list_code_for_editors(&self) -> Vec<(String, ModKind, String)> {
        // A JSON string is a TypeScript string too.
        let quote = |text: &str| serde_json::Value::from(text).to_string();
        let describe = |mod_id: String| {
            let copies = self.find_mod_folders(&mod_id).into_iter().flatten();
            let found_mod = copies.into_iter().next()?;
            // Relative, so that the folder can be moved.
            let mods = match self.is_in_your_folder(&found_mod.folder) {
                true => "../../mods",
                false => "../built-in-mods",
            };
            let entry_file = &found_mod.code.as_ref()?.entry_file;
            let entry = Path::new(mods).join(&found_mod.id).join(entry_file);
            let entry = quote(&entry.to_string_lossy());
            let code = format!("typeof import({entry}).default");
            Some((quote(&mod_id), found_mod.kind, code))
        };
        self.list_mods().into_iter().filter_map(describe).collect()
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

fn is_site_mod_folder(mod_folder: &Path) -> bool {
    mod_folder.join(MANIFEST_OF_SITE_MODS).is_file()
}

impl FileStamps {
    /// Doesn't follow links, because a site mod can't have any.
    fn add_every_file_in(&mut self, mod_folder: &Path) {
        let mut folders = vec![mod_folder.to_path_buf()];
        while let Some(folder) = folders.pop() {
            let entries = fs::read_dir(folder).into_iter().flatten().flatten();
            let mut paths: Vec<_> = entries.map(|entry| entry.path()).collect();
            paths.sort();
            for path in paths {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                let is_folder = fs::symlink_metadata(&path).is_ok_and(|details| details.is_dir());
                if name.starts_with('.') {
                    continue;
                } else if self.0.len() >= MOST_WATCHED_FILES_OF_A_SITE_MOD {
                    return;
                } else if is_folder {
                    folders.push(path);
                } else {
                    self.add_file(path);
                }
            }
        }
    }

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

fn read_text_file(path: PathBuf) -> TextFile {
    TextFile {
        text: fs::read_to_string(&path).map_err(|error| format!("could not be read: {error}")),
        path,
    }
}

/// Editors look again at whatever is written.
fn write_file_if_different(path: &Path, contents: &str) -> Result<()> {
    match fs::read_to_string(path).is_ok_and(|written| written == contents) {
        true => Ok(()),
        false => write_file(path, contents),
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

/// Reads the `mod.json` in this folder, which may also be a copy of a mod.
pub fn read_mod_description(mod_id: &str, folder: &Path) -> Result<FoundMod> {
    let path = folder.join("mod.json");
    let text =
        fs::read_to_string(&path).with_context(|| format!("could not read {}", path.display()))?;
    let description: ModDescriptionFile =
        serde_json::from_str(&text).with_context(|| path.display().to_string())?;
    let (code, permissions) = match description.r#type {
        ModKind::Site => (None, read_permissions(&description)),
        ModKind::View | ModKind::Data => (
            Some(read_mod_code(description.entry, description.core)),
            Ok(Vec::new()),
        ),
    };
    let keep_if_any = |text: Option<String>| text.filter(|text| !text.trim().is_empty());
    Ok(FoundMod {
        id: mod_id.into(),
        title: keep_if_any(description.title),
        description: keep_if_any(description.description),
        kind: description.r#type,
        folder: folder.into(),
        code: code
            .transpose()
            .with_context(|| path.display().to_string())?,
        permissions: permissions.with_context(|| path.display().to_string())?,
    })
}

fn read_mod_code(entry: Option<String>, core: Option<String>) -> Result<ModCode> {
    let entry_file = entry.context("missing field `entry`")?;
    let core_version = core.context("missing field `core`")?;
    let is_inside_folder = Path::new(&entry_file)
        .components()
        .all(|part| matches!(part, Component::Normal(_)));
    if entry_file.is_empty() || !is_inside_folder {
        bail!("\"entry\" must be a file in the mod's own folder");
    }
    Ok(ModCode {
        entry_file,
        core_version,
    })
}

fn read_permissions(description: &ModDescriptionFile) -> Result<Vec<String>> {
    if description.entry.is_some() || description.core.is_some() {
        bail!(
            "a site mod has no \"entry\" or \"core\". Its {MANIFEST_OF_SITE_MODS} names its files"
        );
    }
    match &description.permissions {
        serde_json::Value::Null => Ok(Vec::new()),
        permissions => Vec::deserialize(permissions)
            .context("\"permissions\" must be a list, such as [\"site:access:all\"]"),
    }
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
    fn every_mod_is_described_by_the_first_copy_that_makes_sense() {
        let folder = TemporaryFolder::new();
        let describe = |kind: &str, more: &str| {
            format!(r#"{{ "type": "{kind}", "entry": "main.js", "core": "1"{more} }}"#)
        };
        let shipped = r#", "title": "Shipped", "description": "It ships.""#;
        for name in ["yours", "broken"] {
            let path = format!("shipped/mods/{name}/mod.json");
            folder.write(&path, &describe("view", shipped));
        }
        let yours = describe("view", r#", "title": "Yours""#);
        folder.write("setup/mods/yours/mod.json", &yours);
        let wrong_title = describe("view", r#", "title": 5"#);
        folder.write("setup/mods/broken/mod.json", &wrong_title);
        folder.write("setup/mods/unreadable/mod.json", "{");
        folder.write(
            "setup/mods/empty/mod.json",
            &describe("data", r#", "title": " ""#),
        );
        let site = r#"{ "type": "site", "title": "Site", "description": "Blocks." }"#;
        folder.write("setup/mods/site/mod.json", site);

        let described = |finder: &ModFinder| -> Vec<_> {
            let mods = finder.describe_installed_mods().into_iter();
            mods.map(|it| (it.id, it.title, it.description, it.kind))
                .collect()
        };
        let expect = |mods: &[(&str, &str, &str, Option<ModKind>)]| -> Vec<_> {
            let mods = mods.iter();
            mods.map(|&(id, title, description, kind)| {
                (id.into(), title.into(), description.into(), kind)
            })
            .collect()
        };
        let finder = finder_in(&folder);
        assert_eq!(
            described(&finder),
            expect(&[
                ("broken", "Shipped", "It ships.", Some(ModKind::View)),
                ("empty", "empty", "", Some(ModKind::Data)),
                ("site", "Site", "Blocks.", Some(ModKind::Site)),
                ("unreadable", "unreadable", "", None),
                ("yours", "Yours", "", Some(ModKind::View)),
            ])
        );
        let refused = finder.find_mod_folders("broken").swap_remove(0);
        let message = refused.unwrap_err().message;
        assert!(message.contains("broken/mod.json"), "{message}");
        assert_eq!(
            described(&finder.ignoring_your_files()),
            expect(&[
                ("broken", "Shipped", "It ships.", Some(ModKind::View)),
                ("yours", "Shipped", "It ships.", Some(ModKind::View)),
            ])
        );
    }

    #[test]
    fn your_copy_comes_before_the_shipped_one() {
        let folder = TemporaryFolder::new();
        folder.write("shipped/mods/tabs/mod.json", GOOD);
        let finder = finder_in(&folder);
        let shipped = FoundMod {
            id: "tabs".into(),
            title: None,
            description: None,
            kind: ModKind::View,
            folder: folder.path().join("shipped/mods/tabs"),
            code: Some(ModCode {
                entry_file: "main.js".into(),
                core_version: "1".into(),
            }),
            permissions: Vec::new(),
        };
        assert_eq!(finder.find_mod_folders("tabs"), [Ok(shipped.clone())]);

        folder.write(
            "setup/mods/tabs/mod.json",
            r#"{ "type": "view", "entry": "src/mine.js", "core": "2", "version": "1.0.0" }"#,
        );
        let yours = FoundMod {
            id: "tabs".into(),
            title: None,
            description: None,
            kind: ModKind::View,
            folder: folder.path().join("setup/mods/tabs"),
            code: Some(ModCode {
                entry_file: "src/mine.js".into(),
                core_version: "2".into(),
            }),
            permissions: Vec::new(),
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
                "unknown variant `theme`, expected one of `view`, `data`, `site`",
            ),
            (
                r#"{ "type": "view", "entry": "../other/main.js", "core": "1" }"#,
                "own folder",
            ),
            (r#"{ "type": "site", "entry": "main.js" }"#, "no \"entry\""),
            (
                r#"{ "type": "site", "permissions": "site:access:all" }"#,
                "must be a list",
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
    fn a_site_mod_has_permissions_and_no_code() {
        let folder = TemporaryFolder::new();
        let finder = finder_in(&folder);
        let find = || finder.find_mod_folders("blocker").remove(0).unwrap();
        folder.write("setup/mods/blocker/mod.json", r#"{ "type": "site" }"#);
        assert_eq!((find().kind, find().code), (ModKind::Site, None));
        assert!(find().permissions.is_empty());
        let description = r#"{ "type": "site", "permissions": ["site:access:all"] }"#;
        folder.write("setup/mods/blocker/mod.json", description);
        assert_eq!(find().permissions, ["site:access:all"]);
    }

    #[test]
    fn every_file_of_your_site_mod_is_watched() {
        let folder = TemporaryFolder::new();
        let finder = finder_in(&folder);
        let look = || finder.look_at_files(["blocker".into()]);
        folder.write("setup/mods/blocker/mod.json", "{");
        assert!(!finder.looks_like_a_site_mod("blocker"));
        folder.write("setup/mods/blocker/manifest.json", "{}");
        assert!(finder.looks_like_a_site_mod("blocker"));
        let mut before = look();
        for file in ["style.css", "a/b/icon.png", "node_modules/x.js"] {
            folder.write(&format!("setup/mods/blocker/{file}"), "");
            let after = look();
            assert_ne!(after, before, "{file}");
            before = after;
        }
        folder.write("setup/mods/blocker/.DS_Store", "");
        assert_eq!(look(), before);

        // Of a shipped one, only what says which version it is.
        folder.write("shipped/mods/blocker/mod.json", "{}");
        folder.write("shipped/mods/blocker/manifest.json", "{}");
        let with_shipped = look();
        assert_ne!(with_shipped, before);
        folder.write("shipped/mods/blocker/style.css", "");
        assert_eq!(look(), with_shipped);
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
        let shipped = TextFile {
            path: folder.path().join("shipped/layout.json"),
            text: Ok("shipped".into()),
        };
        assert_eq!(finder.read_layout_files(), std::slice::from_ref(&shipped));

        folder.write("setup/layout.json", "not even JSON");
        let yours = TextFile {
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
    fn your_copy_of_a_theme_comes_before_the_shipped_one() {
        let folder = TemporaryFolder::new();
        folder.write("shipped/themes/dark.json", "shipped");
        let finder = finder_in(&folder);
        let file = |path: &str, text: &str| TextFile {
            path: folder.path().join(path),
            text: Ok(text.into()),
        };
        let shipped = file("shipped/themes/dark.json", "shipped");
        let found = finder.read_theme_files();
        assert_eq!(found.settings, None);
        assert_eq!(found.themes["dark"], std::slice::from_ref(&shipped));

        let before = finder.look_at_files([]);
        folder.write("setup/settings.json", "{}");
        let with_settings = finder.look_at_files([]);
        assert_ne!(with_settings.themes, before.themes);
        folder.write("setup/themes/dark.json", "yours");
        assert_ne!(finder.look_at_files([]).themes, with_settings.themes);

        let found = finder.read_theme_files();
        assert_eq!(found.settings, Some(file("setup/settings.json", "{}")));
        let yours = file("setup/themes/dark.json", "yours");
        assert_eq!(found.themes["dark"], [yours, shipped.clone()]);

        let found = finder.ignoring_your_files().read_theme_files();
        assert_eq!(found.settings, None);
        assert_eq!(found.themes["dark"], [shipped]);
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
    fn the_reference_folder_is_replaced_at_every_start() {
        let folder = TemporaryFolder::new();
        let finder = finder_in(&folder);
        let write = |text: &str| {
            let types = [("core-tabs.d.ts".to_string(), text.to_string())];
            let library = [("index.js", text)];
            finder.write_reference_folder(&types, &library).unwrap();
        };
        folder.write("shipped/layout.json", "the layout");
        folder.write("shipped/themes/light.json", "a theme");
        folder.write("shipped/mods/tabs/mod.json", GOOD);
        folder.write("shipped/mods/tabs/parts/row.js", "a row");
        folder.write("shipped/mods/blocker/manifest.json", "{}");
        // From a version of the browser without this folder.
        folder.write("setup/types/core.d.ts", "old");
        folder.write("setup/types/component-library/index.js", "old");
        write("old");
        assert!(!folder.path().join("setup/types").exists());
        assert!(folder.read("setup/.gitignore").contains("/SKILL.md"));

        folder.write("setup/.gitignore", "mine");
        folder.write("setup/jsconfig.json", "out of date");
        folder.write("setup/reference/built-in-mods/gone/main.js", "");
        folder.write("setup/types/mine.d.ts", "mine");
        write("new");
        let reference = |path: &str| folder.read(&format!("setup/reference/{path}"));
        assert_eq!(reference("api/core-tabs.d.ts"), "new");
        assert!(reference("component-library/index.js").ends_with("\nnew"));
        assert_eq!(reference("defaults/layout.json"), "the layout");
        assert_eq!(reference("defaults/themes/light.json"), "a theme");
        assert_eq!(reference("built-in-mods/tabs/mod.json"), GOOD);
        assert_eq!(reference("built-in-mods/tabs/parts/row.js"), "a row");
        assert!(reference("schemas/layout.schema.json").contains("floating"));
        // Git ignores all of it, also if your own file doesn't say so.
        assert!(reference(".gitignore").ends_with("\n*\n"));
        assert!(reference("AGENTS.md").contains("Never edit anything in this folder."));
        assert_eq!(reference("CLAUDE.md"), "@AGENTS.md\n");
        let mods = folder.path().join("setup/reference/built-in-mods");
        assert!(!mods.join("gone").exists() && !mods.join("blocker").exists());
        assert!(folder.read("setup/jsconfig.json").contains("checkJs"));
        assert_eq!(folder.read("setup/.gitignore"), "mine");
        assert_eq!(folder.read("setup/types/mine.d.ts"), "mine");
    }

    #[test]
    fn your_layout_follows_the_shipped_one_until_you_change_it() {
        let folder = TemporaryFolder::new();
        let finder = finder_in(&folder);
        let start = |shipped: &str| {
            folder.write("shipped/layout.json", shipped);
            finder.write_reference_folder(&[], &[]).unwrap();
            folder.read("setup/layout.json")
        };
        assert_eq!(start("first"), "first");
        assert_eq!(start("second"), "second");
        folder.write("setup/layout.json", "mine");
        assert_eq!(start("second"), "mine");
        assert_eq!(start("third"), "mine");
        // To go back, you delete it.
        fs::remove_file(folder.path().join("setup/layout.json")).unwrap();
        assert_eq!(start("third"), "third");
    }

    #[test]
    fn a_layout_from_before_there_were_defaults_stays() {
        let folder = TemporaryFolder::new();
        folder.write("shipped/layout.json", "shipped");
        folder.write("setup/layout.json", "mine");
        finder_in(&folder).write_reference_folder(&[], &[]).unwrap();
        assert_eq!(folder.read("setup/layout.json"), "mine");
    }

    #[test]
    fn the_guide_for_agents_is_replaced_at_every_start() {
        let folder = TemporaryFolder::new();
        let finder = finder_in(&folder);
        let files = ["setup/SKILL.md", "setup/AGENTS.md", "setup/CLAUDE.md"];
        let written = || files.map(|file| folder.read(file));
        finder.write_guide_for_agents().unwrap();
        let first = written();
        assert!(first[0].starts_with("---\nname: change-mod-writing\n"));
        assert!(first[1].contains("`SKILL.md`"));
        assert!(first[1].contains("`AGENTS.user.md`"));
        assert_eq!(first[2], "@AGENTS.md\n@AGENTS.user.md\n");
        assert!(folder.read("setup/AGENTS.user.md").contains("Optional"));

        folder.write("setup/AGENTS.user.md", "mine");
        for file in files {
            folder.write(file, "out of date");
        }
        finder.write_guide_for_agents().unwrap();
        assert_eq!(written(), first);
        assert_eq!(folder.read("setup/AGENTS.user.md"), "mine");
    }

    #[test]
    fn the_types_list_the_copy_of_each_data_mod_that_would_run() {
        let folder = TemporaryFolder::new();
        let finder = finder_in(&folder);
        finder.write_reference_folder(&[], &[]).unwrap();
        let describe =
            |kind: &str| format!(r#"{{"type": "{kind}", "entry": "main.js", "core": "1"}}"#);
        folder.write("setup/mods/yours/mod.json", &describe("data"));
        folder.write("setup/mods/panel/mod.json", &describe("view"));
        folder.write("setup/mods/broken/mod.json", "{");
        folder.write("shipped/mods/broken/mod.json", &describe("data"));
        finder.describe_installed_mods_for_editors().unwrap();
        let types = folder.read("setup/reference/api/data-mods.d.ts");
        let shipped = r#""broken": typeof import("../built-in-mods/broken/main.js").default;"#;
        assert!(types.contains(shipped), "{types}");
        let yours = r#""yours": typeof import("../../mods/yours/main.js").default;"#;
        assert!(types.contains(yours), "{types}");
        assert!(!types.contains("panel"), "{types}");
        let actions = folder.read("setup/reference/api/actions.d.ts");
        for expected in [
            r#""yours": ActionsOfDataMod<typeof import("../../mods/yours/main.js").default>;"#,
            r#""panel": ActionsOfViewMod<typeof import("../../mods/panel/main.js").default>;"#,
        ] {
            assert!(actions.contains(expected), "{actions}");
        }
    }
}
