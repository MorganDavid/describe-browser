//! Finds the config in use, and in it the folders of a mod, and the text of `layout.json`,
//! `shortcuts.json`, `config.json` and themes, then the built-in ones in the app. Also reads
//! `settings.json`, at the top of the setup folder. Nothing else knows where they live, or how
//! `mod.json` is read. See docs/22-configs-plan.md.

mod config_of_a_new_user;
mod reference_folder;

use anyhow::{Context as _, Result, anyhow, bail, ensure};
use config_of_a_new_user::{
    CONFIG_OF_A_NEW_USER, give_config_to_new_user, update_config_if_unchanged,
};
use reference_folder::{ReferenceFolder, remove_old_types};
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::OsString,
    fmt, fs,
    os::unix::fs::MetadataExt,
    path::{Component, Path, PathBuf},
    sync::{Arc, OnceLock},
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
  "include": ["reference/api"]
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

/// The configs that run from the app, and can't be edited. A copy of each is in
/// `reference/configs/`.
pub const DEFAULT_CONFIGS: [&str; 1] = ["default-modern"];
/// Used without a `config` in `settings.json`, and whenever the one named can't be.
pub const DEFAULT_CONFIG: &str = DEFAULT_CONFIGS[0];
/// No folder in `configs/` may start with this, so that it can't be taken for a default.
const START_OF_DEFAULTS: &str = "default-";

/// The browser's own actions start with this, such as in `shortcuts.json`. So no mod can
/// have it as its name.
pub const NAME_OF_THE_BROWSER: &str = "browser";

/// A config and the app's folder are arranged the same way: `mods/`, `themes/` and
/// `shortcuts.json`. Only a config has a `layout.json` and a `config.json`. Every clone uses
/// the same config, which is chosen once.
#[derive(Clone)]
pub struct ModFinder {
    setup_folder: PathBuf,
    shipped_folder: PathBuf,
    ignores_your_files: bool,
    config_in_use: Arc<OnceLock<ConfigInUse>>,
}

/// The config that runs, chosen at the start from `settings.json`.
#[derive(Clone, Debug, PartialEq)]
pub struct ConfigInUse {
    /// The name of its folder, which is what `settings.json` says.
    pub name: String,
    /// What people call it: the `name` in its `config.json`, or else the name of its folder.
    pub title: String,
    pub folder: PathBuf,
    /// Whether it is a default, which runs from the app and can't be edited.
    pub runs_from_the_app: bool,
    /// Why the config that `settings.json` names isn't used, or why that file can't be read.
    pub problems: Vec<String>,
    /// About what `settings.json` has that is ignored.
    pub warnings: Vec<String>,
}

/// Which config `settings.json` names now. Only the one chosen at the start runs.
#[derive(Clone, Debug, PartialEq)]
pub struct ConfigNamedInSettings {
    /// A default if the one named can't be used.
    pub name: String,
    /// What people call it.
    pub title: String,
    /// Why the one named can't be used.
    pub problems: Vec<String>,
    /// About what `settings.json` has that is ignored.
    pub warnings: Vec<String>,
}

/// A config that the user can choose.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListedConfig {
    /// What `settings.json` says to use it.
    pub name: String,
    /// What people call it. Two configs may have the same one.
    pub title: String,
    /// Whether it is one that ships with the browser.
    pub is_default: bool,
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
    /// The `config.json` of the config in use, if it has one.
    pub config: Option<TextFile>,
    /// Every copy of each theme, by its name, in the order to try them.
    pub themes: BTreeMap<String, Vec<TextFile>>,
}

/// Both matter, because the config's only says what is different.
#[derive(Clone, Debug, PartialEq)]
pub struct ShortcutFiles {
    /// The `shortcuts.json` of the config in use, if it has one.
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
    /// The config's `config.json`, and every copy of every theme.
    pub themes: FileStamps,
    /// `settings.json`, at the top of the setup folder.
    pub settings: FileStamps,
    /// The folder of each of your configs, and its `config.json`.
    pub configs: FileStamps,
    /// The folder in the config of each mod that was asked about, by its ID.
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
    /// Where its code is: in the app if the config only links to it.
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

/// What `use` in a `mod.json` starts with, such as `core/history` for the app's `history`.
const START_OF_APP_MODS: &str = "core/";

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
    /// `None` if its `mod.json` doesn't make sense.
    pub kind: Option<ModKind>,
}

/// Why a mod can't be used.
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
    /// Only in a link to an app mod, which has nothing else.
    r#use: Option<String>,
    title: Option<String>,
    description: Option<String>,
    r#type: Option<ModKind>,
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
            config_in_use: Arc::default(),
        }
    }

    /// Finds only what is shipped, for when your mods are broken: the default config, and
    /// no `settings.json`. Your files stay as they are, and your data is the same.
    pub fn ignoring_your_files(self) -> Self {
        Self {
            ignores_your_files: true,
            config_in_use: Arc::default(),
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

    /// Gives a new user a config of their own, `configs/my-config/`, and chooses it. Later,
    /// copies the default into it again, for as long as nobody changed it. Call this before
    /// the config is chosen. If it fails, a default can still run.
    pub fn prepare_config_of_a_new_user(&self) -> Result<()> {
        if self.ignores_your_files {
            return Ok(());
        }
        let has_settings = fs::symlink_metadata(self.setup_folder.join("settings.json")).is_ok();
        // `my-config` may be there without settings, if the browser was stopped in between.
        let mut configs = self.list_your_configs().into_iter();
        let has_other_configs = configs.any(|name| name != CONFIG_OF_A_NEW_USER);
        if !has_settings && !has_other_configs {
            give_config_to_new_user(&self.setup_folder, &self.shipped_folder)
                .context("could not give you a config of your own")?;
        }
        update_config_if_unchanged(&self.setup_folder, &self.shipped_folder)
            .context("could not bring configs/my-config up to date")
    }

    /// Chooses the config that `settings.json` names, the first time anything asks. After that
    /// it stays the same, also in every clone, until the browser starts again.
    pub fn choose_config_from_settings(&self) -> &ConfigInUse {
        self.config_in_use.get_or_init(|| {
            let named = self.read_config_named_in_settings();
            let runs_from_the_app = DEFAULT_CONFIGS.contains(&named.name.as_str());
            ConfigInUse {
                folder: self.find_config_folder(&named.name),
                name: named.name,
                title: named.title,
                runs_from_the_app,
                problems: named.problems,
                warnings: named.warnings,
            }
        })
    }

    /// Which config `settings.json` names now, whatever runs. Without your files, always the
    /// default.
    pub fn read_config_named_in_settings(&self) -> ConfigNamedInSettings {
        let settings = self.read_settings_file();
        let (name, mut problems, warnings) = match &settings {
            None => (None, Vec::new(), Vec::new()),
            Some(file) => read_config_in_settings(file),
        };
        // An agent may have copied a default into the wrong place.
        for folder in self.list_your_configs() {
            if folder.starts_with(START_OF_DEFAULTS) && name.as_deref() != Some(&folder) {
                let folder = self.setup_folder.join("configs").join(folder);
                problems.push(format!(
                    "{}: {}",
                    folder.display(),
                    say_defaults_are_not_here()
                ));
            }
        }
        let name = match name {
            Some(name) => match self.check_config_name(&name) {
                Ok(()) => name,
                Err(problem) => {
                    let path = self.setup_folder.join("settings.json");
                    problems.push(format!("{}: {problem}", path.display()));
                    DEFAULT_CONFIG.into()
                }
            },
            None => DEFAULT_CONFIG.into(),
        };
        ConfigNamedInSettings {
            title: read_title_of_config(&self.find_config_folder(&name), &name),
            name,
            problems,
            warnings,
        }
    }

    fn check_config_name(&self, name: &str) -> Result<(), String> {
        if DEFAULT_CONFIGS.contains(&name) {
            return Ok(());
        }
        if !is_mod_name(name) {
            return Err(format!(
                "\"config\" must be the name of a folder in configs/, not {name:?}"
            ));
        }
        let folder = self.setup_folder.join("configs").join(name);
        if name.starts_with(START_OF_DEFAULTS) {
            return Err(format!(
                "{}: {}",
                folder.display(),
                say_defaults_are_not_here()
            ));
        }
        if !folder.is_dir() {
            let mut there_are = self.list_your_configs();
            there_are.extend(DEFAULT_CONFIGS.map(String::from));
            return Err(format!(
                "there is no configs/{name}. There are: {}",
                there_are.join(", ")
            ));
        }
        Ok(())
    }

    /// The folders in `configs/`, by name.
    pub fn list_your_configs(&self) -> Vec<String> {
        let entries = fs::read_dir(self.setup_folder.join("configs"))
            .into_iter()
            .flatten();
        let mut names: Vec<_> = entries
            .flatten()
            .filter(|entry| entry.path().is_dir())
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|name| !name.starts_with('.'))
            .collect();
        names.sort();
        names
    }

    /// Every config that can be chosen: yours by name, and then the defaults.
    pub fn list_configs(&self) -> Vec<ListedConfig> {
        let mut names = self.list_your_configs();
        names.retain(|name| is_mod_name(name) && !name.starts_with(START_OF_DEFAULTS));
        names.extend(DEFAULT_CONFIGS.map(String::from));
        let describe = |name: String| ListedConfig {
            title: read_title_of_config(&self.find_config_folder(&name), &name),
            is_default: DEFAULT_CONFIGS.contains(&name.as_str()),
            name,
        };
        names.into_iter().map(describe).collect()
    }

    /// Names this config in `settings.json`, for the next start. Everything else in there
    /// stays. Changes nothing if the config can't be used, or if the file has a mistake.
    pub fn name_config_in_settings(&self, name: &str) -> Result<()> {
        self.check_config_name(name).map_err(anyhow::Error::msg)?;
        let path = self.setup_folder.join("settings.json");
        // Also when your files are ignored, or the rest of it would be lost.
        let mut settings = match read_file_if_there(path.clone()) {
            None => serde_json::Map::from_iter([(
                "$schema".to_string(),
                "./reference/schemas/settings.schema.json".into(),
            )]),
            Some(file) => file
                .text
                .and_then(|text| serde_json::from_str(&text).map_err(|error| error.to_string()))
                .map_err(|error| anyhow!("{}: {error}", path.display()))?,
        };
        let before = settings.insert("config".into(), name.into());
        if before.as_ref().and_then(|before| before.as_str()) == Some(name) {
            return Ok(());
        }
        let settings = serde_json::to_string_pretty(&settings)?;
        write_file(&path, &format!("{settings}\n"))
    }

    /// For a new copy of a default: `my-config`, or `my-config-2` if that is there.
    fn find_free_config_name(&self) -> String {
        let taken = self.list_your_configs();
        let later_names = (2..).map(|number| format!("{CONFIG_OF_A_NEW_USER}-{number}"));
        let mut names = std::iter::once(CONFIG_OF_A_NEW_USER.to_string()).chain(later_names);
        names.find(|name| !taken.contains(name)).unwrap_or_default()
    }

    fn find_config_folder(&self, name: &str) -> PathBuf {
        match DEFAULT_CONFIGS.contains(&name) {
            true => self.shipped_folder.join("configs").join(name),
            false => self.setup_folder.join("configs").join(name),
        }
    }

    /// The folder of the config in use.
    fn config_folder(&self) -> &Path {
        &self.choose_config_from_settings().folder
    }

    /// Every copy of `layout.json`, in the order to try them: the config's, and then the
    /// default's.
    pub fn read_layout_files(&self) -> Vec<TextFile> {
        let default = self.find_config_folder(DEFAULT_CONFIG).join("layout.json");
        let config = self.config_folder().join("layout.json");
        let has_one = config != default && fs::symlink_metadata(&config).is_ok();
        let config = has_one.then(|| read_text_file(config));
        config
            .into_iter()
            .chain([read_text_file(default)])
            .collect()
    }

    pub fn read_shortcut_files(&self) -> ShortcutFiles {
        ShortcutFiles {
            yours: read_file_if_there(self.config_folder().join("shortcuts.json")),
            shipped: read_text_file(self.shipped_folder.join("shortcuts.json")),
        }
    }

    /// `None` if you don't have one, or if yours are ignored.
    pub fn read_settings_file(&self) -> Option<TextFile> {
        let path = self.setup_folder.join("settings.json");
        read_file_if_there(path).filter(|_| !self.ignores_your_files)
    }

    /// The config's `config.json`, and every theme, the config's and the built-in ones.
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
            config: read_file_if_there(self.config_folder().join("config.json")),
            themes,
        }
    }

    /// What is in the setup folder but never runs, in words for people: files at the top,
    /// where they were before there were configs, and edits to a default's copy in
    /// `reference/`.
    pub fn find_files_that_never_run(&self) -> Vec<String> {
        let config = self.choose_config_from_settings();
        let new_config = self.find_free_config_name();
        let copy_a_default = |default: &str| {
            format!(
                "To change {default}, copy it with `cp -R reference/configs/{default} \
                 configs/{new_config}`, set \"config\": \"{new_config}\" in settings.json, and \
                 have the user choose Mods → Restart Browser"
            )
        };
        let mut found = Vec::new();
        for name in ["mods", "themes", "layout.json", "shortcuts.json"] {
            let path = self.setup_folder.join(name);
            if fs::symlink_metadata(&path).is_err() {
                continue;
            }
            let instead = match config.runs_from_the_app {
                false => format!("Move it into configs/{}/{name}", config.name),
                true => format!(
                    "{} is in use, which runs from the app. {} …. Then move this into \
                     configs/{new_config}/{name}",
                    config.name,
                    copy_a_default(&config.name)
                ),
            };
            found.push(format!(
                "{}: the browser no longer reads this at the top of the setup folder, only in \
                 the config in use. {instead}",
                path.display()
            ));
        }
        for default in DEFAULT_CONFIGS {
            let reference = self.reference_folder();
            if let Some(edited) =
                reference.find_edit_of_default_config(&self.shipped_folder, default)
            {
                let instead = match config.runs_from_the_app {
                    false => format!("Edit configs/{} instead, which is in use", config.name),
                    true => format!("{} …. Then edit there", copy_a_default(default)),
                };
                found.push(format!(
                    "{}: an edit in reference/ never runs. The browser writes that folder again at \
                     every start, and runs {default} from the app. {instead}",
                    edited.display(),
                ));
            }
        }
        found
    }

    /// Whether the config's folder of this mod looks like a site mod, even if its `mod.json`
    /// can't be understood.
    pub fn looks_like_a_site_mod(&self, mod_id: &str) -> bool {
        is_mod_name(mod_id) && is_site_mod_folder(&self.mods_folder().join(mod_id))
    }

    /// The ID of every mod in the config in use, whether or not it can be used.
    pub fn list_mods(&self) -> BTreeSet<String> {
        // A folder that isn't there has no mods in it.
        let entries = fs::read_dir(self.mods_folder()).into_iter().flatten();
        entries
            .flatten()
            .filter(|entry| entry.path().join("mod.json").is_file())
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|name| !name.starts_with('.'))
            .collect()
    }

    /// What to call each installed mod, and what it does, in the order of their IDs. Also if
    /// its code doesn't work.
    pub fn describe_installed_mods(&self) -> Vec<InstalledMod> {
        let describe = |id: String| {
            let found_mod = self.find_mod(&id).ok();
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

    /// A mod of the config in use. If its folder there is only a link, the mod in the app.
    pub fn find_mod(&self, mod_id: &str) -> Result<FoundMod, ModFailure> {
        self.read_mod(mod_id).map_err(|error| ModFailure {
            mod_id: mod_id.into(),
            message: format!("{error:#}"),
        })
    }

    fn read_mod(&self, mod_id: &str) -> Result<FoundMod> {
        if !is_mod_name(mod_id) {
            bail!("not a mod's name. It should be the name of a folder in \"mods\"");
        }
        if mod_id == NAME_OF_THE_BROWSER {
            bail!(
                "no mod can be called \"{mod_id}\", because the browser's own actions start with \
                 that. Give its folder another name"
            );
        }
        let folder = self.mods_folder().join(mod_id);
        if !folder.is_dir() {
            let mut message = format!("not installed. It should be in {}", folder.display());
            if self.app_mods_folder().join(mod_id).is_dir() {
                let config = &self.choose_config_from_settings().name;
                message.push_str(&format!(
                    ". To use the one that comes with the app, run `mkdir -p \
                     configs/{config}/mods && cp -R reference/app-mod-links/{mod_id} \
                     configs/{config}/mods/{mod_id}`"
                ));
            }
            bail!(message);
        }
        match read_link(&folder)? {
            None => read_mod_description(mod_id, &folder),
            Some(used) => {
                let path = folder.join("mod.json");
                self.read_app_mod(mod_id, &used)
                    .with_context(|| path.display().to_string())
            }
        }
    }

    /// `used` is what the link says.
    fn read_app_mod(&self, mod_id: &str, used: &str) -> Result<FoundMod> {
        let Some(name) = used.strip_prefix(START_OF_APP_MODS) else {
            bail!("\"use\" must be \"{START_OF_APP_MODS}\" and the name of an app mod");
        };
        let folder = self.app_mods_folder().join(name);
        if !is_mod_name(name) || !folder.is_dir() {
            let there_are = self.list_app_mods();
            bail!(
                "the app has no mod \"{used}\". It has: {}",
                there_are.join(", ")
            );
        }
        // Its data, its actions and the mods that use it all go by this name.
        ensure!(
            name == mod_id,
            "a link to \"{used}\" must be in a folder called \"{name}\""
        );
        read_mod_description(mod_id, &folder)
    }

    /// What `use` can say.
    fn list_app_mods(&self) -> Vec<String> {
        let entries = fs::read_dir(self.app_mods_folder()).into_iter().flatten();
        let names = entries
            .flatten()
            .filter(|entry| entry.path().join("mod.json").is_file())
            .filter_map(|entry| entry.file_name().into_string().ok());
        let mut names: Vec<_> = names
            .map(|name| format!("{START_OF_APP_MODS}{name}"))
            .collect();
        names.sort();
        names
    }

    /// Whether this folder of a mod is in the config in use, and not run from the app.
    pub fn is_in_your_folder(&self, mod_folder: &Path) -> bool {
        let config = self.choose_config_from_settings();
        !config.runs_from_the_app && mod_folder.starts_with(&config.folder)
    }

    /// Notes what the layout, the shortcuts, the themes, `settings.json` and these mods of the
    /// config look like now. Look before reading them, so that a save in between isn't missed.
    /// The app's own mods don't change while it runs.
    pub fn look_at_files(&self, mod_ids: impl IntoIterator<Item = String>) -> FilesSeen {
        let mut seen = FilesSeen::default();
        for file in self.read_layout_files() {
            seen.layout.add_file(file.path);
        }
        for folder in self.folders_to_search() {
            seen.shortcuts.add_file(folder.join("shortcuts.json"));
            seen.themes.add_folder(&folder.join("themes"), 0);
        }
        seen.themes
            .add_file(self.config_folder().join("config.json"));
        if !self.ignores_your_files {
            seen.settings
                .add_file(self.setup_folder.join("settings.json"));
        }
        for name in self.list_your_configs() {
            let folder = self.find_config_folder(&name);
            seen.configs.add_file(folder.join("config.json"));
            seen.configs.add_file(folder);
        }
        for mod_id in mod_ids {
            let mut stamps = FileStamps::default();
            if is_mod_name(&mod_id) {
                let mod_folder = self.mods_folder().join(&mod_id);
                match is_site_mod_folder(&mod_folder) {
                    true => stamps.add_every_file_in(&mod_folder),
                    false => stamps.add_folder(&mod_folder, 0),
                }
            }
            seen.mods.insert(mod_id, stamps);
        }
        seen
    }

    /// The config's first, then the app's.
    fn folders_to_search(&self) -> Vec<&Path> {
        vec![self.config_folder(), &self.shipped_folder]
    }

    /// The only place where mods are found.
    fn mods_folder(&self) -> PathBuf {
        self.config_folder().join("mods")
    }

    /// Those that a config can link to.
    fn app_mods_folder(&self) -> PathBuf {
        self.shipped_folder.join("mods")
    }

    /// Writes `reference/` in your setup folder, for agents, editors and `check`, and the
    /// settings that make editors use the types in it. Replaces those from the last start.
    /// Each file of `types` and `component_library` has a name and its text.
    pub fn write_reference_folder(
        &self,
        types: &[(String, String)],
        component_library: &[(&str, &str)],
    ) -> Result<()> {
        fs::create_dir_all(&self.setup_folder)
            .with_context(|| format!("could not create {}", self.setup_folder.display()))?;
        self.reference_folder().write(
            types,
            component_library,
            &self.shipped_folder,
            &DEFAULT_CONFIGS,
        )?;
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
        let all = match self.ignores_your_files {
            true => Self::new(self.setup_folder.clone(), self.shipped_folder.clone()),
            false => self.clone(),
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
        // Only the config in use is checked. A default isn't in the setup folder.
        let config = self.choose_config_from_settings();
        if !config.runs_from_the_app {
            let mods = format!("configs/{}/mods", config.name);
            let include = settings["include"]
                .as_array_mut()
                .context("no \"include\"")?;
            include.push(mods.clone().into());
            let site_mods = self.list_mods().into_iter();
            let site_mods = site_mods
                .filter(|mod_id| is_site_mod_folder(&config.folder.join("mods").join(mod_id)));
            let folders: Vec<_> = site_mods.map(|mod_id| format!("{mods}/{mod_id}")).collect();
            settings["exclude"] = folders.into();
        } else {
            settings["exclude"] = Vec::<String>::new().into();
        }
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
            let found_mod = self.find_mod(&mod_id).ok()?;
            // Relative, so that the folder can be moved. A default's own mods are in the app,
            // so the copy in `reference/` stands in for them.
            let config = self.choose_config_from_settings();
            let is_the_configs = found_mod.folder.starts_with(&config.folder);
            let mods = match (is_the_configs, config.runs_from_the_app) {
                (true, false) => format!("../../configs/{}/mods", config.name),
                (true, true) => format!("../configs/{}/mods", config.name),
                (false, _) => "../app-mods".into(),
            };
            let entry_file = &found_mod.code.as_ref()?.entry_file;
            let entry = Path::new(&mods).join(&found_mod.id).join(entry_file);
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

/// What `settings.json` names, why it can't be read, and what in it is ignored.
fn read_config_in_settings(file: &TextFile) -> (Option<String>, Vec<String>, Vec<String>) {
    let path = file.path.display();
    let settings = file.text.as_ref().map_err(String::clone).and_then(|text| {
        serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(text)
            .map_err(|error| error.to_string())
    });
    let settings = match settings {
        Ok(settings) => settings,
        Err(error) => {
            let problem = format!("{path}: {error}");
            return (None, vec![problem], Vec::new());
        }
    };
    let mut warnings = Vec::new();
    for key in settings.keys() {
        match key.as_str() {
            "$schema" | "config" | "siteMods" => {}
            "theme" => warnings.push(format!(
                "{path}: \"theme\" is ignored here. It is in the config's config.json now"
            )),
            _ => warnings.push(format!("{path}: there is no setting {key:?}")),
        }
    }
    match settings.get("config") {
        None => (None, Vec::new(), warnings),
        Some(serde_json::Value::String(name)) => (Some(name.clone()), Vec::new(), warnings),
        Some(_) => {
            let problem = format!(
                "{path}: \"config\" must be the name of a config, such as \"{DEFAULT_CONFIG}\"."
            );
            (None, vec![problem], warnings)
        }
    }
}

fn say_defaults_are_not_here() -> String {
    format!(
        "no config in configs/ can have a name that starts with \"{START_OF_DEFAULTS}\", \
         because the defaults run from the app. Rename the folder, such as to \"my-modern\", and \
         set \"config\" in settings.json to that"
    )
}

/// The `name` in its `config.json`, or else the name of its folder.
fn read_title_of_config(folder: &Path, name: &str) -> String {
    let text = fs::read_to_string(folder.join("config.json")).unwrap_or_default();
    let config: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
    match config["name"].as_str().map(str::trim) {
        Some(title) if !title.is_empty() => title.into(),
        _ => name.into(),
    }
}

/// `None` if there is none. A broken link counts as one, so that it is reported.
fn read_file_if_there(path: PathBuf) -> Option<TextFile> {
    fs::symlink_metadata(&path)
        .is_ok()
        .then(|| read_text_file(path))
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

fn read_description_file(folder: &Path) -> Result<ModDescriptionFile> {
    let path = folder.join("mod.json");
    let text =
        fs::read_to_string(&path).with_context(|| format!("could not read {}", path.display()))?;
    serde_json::from_str(&text).with_context(|| path.display().to_string())
}

/// Which app mod the `mod.json` in this folder links to, if it does.
fn read_link(folder: &Path) -> Result<Option<String>> {
    let description = read_description_file(folder)?;
    let has_more = description.r#type.is_some()
        || description.entry.is_some()
        || description.core.is_some()
        || description.title.is_some()
        || description.description.is_some()
        || !description.permissions.is_null();
    ensure!(
        description.r#use.is_none() || !has_more,
        "{}: with \"use\", the app's own mod.json says everything else. To change the mod, \
         replace this folder with its code: see AGENTS.md in it",
        folder.join("mod.json").display()
    );
    Ok(description.r#use)
}

/// Reads the `mod.json` in this folder, which may also be a copy of a mod. It isn't a link.
pub fn read_mod_description(mod_id: &str, folder: &Path) -> Result<FoundMod> {
    let path = folder.join("mod.json");
    let description = read_description_file(folder)?;
    let kind = description.r#type.context("missing field `type`");
    let kind = kind.with_context(|| path.display().to_string())?;
    let (code, permissions) = match kind {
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
        kind,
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

    /// Uses the config `test`, unless the test wrote another `settings.json` first.
    fn finder_in(folder: &TemporaryFolder) -> ModFinder {
        if !folder.path().join("setup/settings.json").exists() {
            folder.write("setup/settings.json", r#"{ "config": "test" }"#);
        }
        fs::create_dir_all(folder.path().join("setup/configs/test")).unwrap();
        ModFinder::new(folder.path().join("setup"), folder.path().join("shipped"))
    }

    #[test]
    fn every_mod_in_the_config_is_described() {
        let folder = TemporaryFolder::new();
        let describe = |kind: &str, more: &str| {
            format!(r#"{{ "type": "{kind}", "entry": "main.js", "core": "1"{more} }}"#)
        };
        let mine = r#", "title": "Mine", "description": "It works.""#;
        for (path, description) in [
            ("mine", describe("view", mine)),
            ("wrong", describe("view", r#", "title": 5"#)),
            ("unreadable", "{".into()),
            ("empty", describe("data", r#", "title": " ""#)),
            ("linked", r#"{ "use": "core/linked" }"#.into()),
            ("site", r#"{ "type": "site", "title": "Site" }"#.into()),
        ] {
            let path = format!("setup/configs/test/mods/{path}/mod.json");
            folder.write(&path, &description);
        }
        let in_the_app = describe("data", r#", "title": "In the app""#);
        for name in ["linked", "not-linked"] {
            folder.write(&format!("shipped/mods/{name}/mod.json"), &in_the_app);
        }
        let finder = finder_in(&folder);
        let mods = finder.describe_installed_mods().into_iter();
        let described: Vec<_> = mods
            .map(|it| (it.id, it.title, it.description, it.kind))
            .collect();
        let expected = [
            ("empty", "empty", "", Some(ModKind::Data)),
            ("linked", "In the app", "", Some(ModKind::Data)),
            ("mine", "Mine", "It works.", Some(ModKind::View)),
            ("site", "Site", "", Some(ModKind::Site)),
            ("unreadable", "unreadable", "", None),
            ("wrong", "wrong", "", None),
        ]
        .map(|(id, title, description, kind)| (id.into(), title.into(), description.into(), kind));
        assert_eq!(described, expected);
    }

    #[test]
    fn a_mod_is_code_in_the_config_or_a_link_to_the_app() {
        let folder = TemporaryFolder::new();
        folder.write("shipped/mods/tabs/mod.json", GOOD);
        let finder = finder_in(&folder);
        let failure = || finder.find_mod("tabs").unwrap_err().message;
        // By itself, a mod in the app never runs.
        assert!(finder.list_mods().is_empty());
        let missing = failure();
        assert!(missing.starts_with("not installed"), "{missing}");
        let how = "cp -R reference/app-mod-links/tabs configs/test/mods/tabs";
        assert!(missing.contains(how), "{missing}");

        let mod_in = |mod_folder: &str, entry_file: &str, core_version: &str| FoundMod {
            id: "tabs".into(),
            title: None,
            description: None,
            kind: ModKind::View,
            folder: folder.path().join(mod_folder),
            code: Some(ModCode {
                entry_file: entry_file.into(),
                core_version: core_version.into(),
            }),
            permissions: Vec::new(),
        };
        let description = "setup/configs/test/mods/tabs/mod.json";
        folder.write(description, r#"{ "$schema": "x", "use": "core/tabs" }"#);
        let in_the_app = mod_in("shipped/mods/tabs", "main.js", "1");
        assert!(!finder.is_in_your_folder(&in_the_app.folder));
        assert_eq!(finder.find_mod("tabs"), Ok(in_the_app));
        assert_eq!(finder.list_mods().into_iter().collect::<Vec<_>>(), ["tabs"]);

        for (link, expected) in [
            (r#"{ "use": "tabs" }"#, "\"use\" must be \"core/\""),
            (
                r#"{ "use": "core/gone" }"#,
                "the app has no mod \"core/gone\". It has: core/other, core/tabs",
            ),
            (r#"{ "use": "core/../tabs" }"#, "the app has no mod"),
            (
                r#"{ "use": "core/other" }"#,
                "must be in a folder called \"other\"",
            ),
            (
                r#"{ "use": "core/tabs", "title": "Mine" }"#,
                "with \"use\", the app's own mod.json says everything else",
            ),
        ] {
            folder.write("shipped/mods/other/mod.json", GOOD);
            folder.write(description, link);
            let message = failure();
            assert!(message.contains(expected), "{message}");
            assert!(message.contains(description), "{message}");
        }

        folder.write(
            description,
            r#"{ "type": "view", "entry": "src/mine.js", "core": "2", "version": "1.0.0" }"#,
        );
        let yours = mod_in("setup/configs/test/mods/tabs", "src/mine.js", "2");
        assert!(finder.is_in_your_folder(&yours.folder));
        assert_eq!(finder.find_mod("tabs"), Ok(yours));
    }

    #[test]
    fn a_bad_description_is_reported() {
        let folder = TemporaryFolder::new();
        let finder = finder_in(&folder);
        for (description, expected) in [
            ("{", "line 1"),
            (r#"{ "entry": "main.js", "core": "1" }"#, "`type`"),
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
            folder.write("setup/configs/test/mods/tabs/mod.json", description);
            let failure = finder.find_mod("tabs").unwrap_err();
            assert_eq!(failure.mod_id, "tabs");
            assert!(failure.message.contains(expected), "{failure}");
            assert!(
                failure
                    .message
                    .contains("setup/configs/test/mods/tabs/mod.json")
            );
        }
    }

    #[test]
    fn every_installed_mod_is_listed_and_says_its_kind() {
        let folder = TemporaryFolder::new();
        let finder = finder_in(&folder);
        assert!(finder.list_mods().is_empty());

        folder.write("setup/configs/test/mods/tabs/mod.json", GOOD);
        let data = GOOD.replace("view", "data");
        folder.write("setup/configs/test/mods/bookmarks/mod.json", &data);
        // It may be a data mod, so whoever asks must be able to say what is wrong.
        folder.write("setup/configs/test/mods/broken/mod.json", "{");
        for not_a_mod in ["notes/main.js", ".hidden/mod.json", "file"] {
            folder.write(&format!("setup/configs/test/mods/{not_a_mod}"), GOOD);
        }
        let listed: Vec<_> = finder.list_mods().into_iter().collect();
        assert_eq!(listed, ["bookmarks", "broken", "tabs"]);
        let kind = |mod_id| finder.find_mod(mod_id).unwrap().kind;
        assert_eq!(kind("bookmarks"), ModKind::Data);
        assert_eq!(kind("tabs"), ModKind::View);
    }

    #[test]
    fn a_site_mod_has_permissions_and_no_code() {
        let folder = TemporaryFolder::new();
        let finder = finder_in(&folder);
        let find = || finder.find_mod("blocker").unwrap();
        folder.write(
            "setup/configs/test/mods/blocker/mod.json",
            r#"{ "type": "site" }"#,
        );
        assert_eq!((find().kind, find().code), (ModKind::Site, None));
        assert!(find().permissions.is_empty());
        let description = r#"{ "type": "site", "permissions": ["site:access:all"] }"#;
        folder.write("setup/configs/test/mods/blocker/mod.json", description);
        assert_eq!(find().permissions, ["site:access:all"]);
    }

    #[test]
    fn every_file_of_your_site_mod_is_watched() {
        let folder = TemporaryFolder::new();
        let finder = finder_in(&folder);
        let look = || finder.look_at_files(["blocker".into()]);
        folder.write("setup/configs/test/mods/blocker/mod.json", "{");
        assert!(!finder.looks_like_a_site_mod("blocker"));
        folder.write("setup/configs/test/mods/blocker/manifest.json", "{}");
        assert!(finder.looks_like_a_site_mod("blocker"));
        let mut before = look();
        for file in ["style.css", "a/b/icon.png", "node_modules/x.js"] {
            folder.write(&format!("setup/configs/test/mods/blocker/{file}"), "");
            let after = look();
            assert_ne!(after, before, "{file}");
            before = after;
        }
        folder.write("setup/configs/test/mods/blocker/.DS_Store", "");
        assert_eq!(look(), before);
    }

    #[test]
    fn a_mod_that_is_nowhere_is_reported() {
        let folder = TemporaryFolder::new();
        let failure = finder_in(&folder).find_mod("tabs").unwrap_err().to_string();
        assert!(failure.starts_with("tabs: not installed"), "{failure}");
        assert!(!failure.contains("app-mod-links"), "{failure}");
    }

    #[test]
    fn a_mod_name_can_not_lead_to_another_folder() {
        let folder = TemporaryFolder::new();
        folder.write("shipped/other/mod.json", GOOD);
        folder.write("shipped/mods/mod.json", GOOD);
        folder.write("shipped/mods/tabs/mod.json", GOOD);
        let elsewhere = folder.path().join("shipped/other").display().to_string();
        for name in ["", ".", "..", "../other", "./tabs", "tabs/", &elsewhere] {
            let failure = finder_in(&folder).find_mod(name).unwrap_err();
            assert!(failure.message.contains("not a mod's name"), "{failure}");
        }
    }

    #[test]
    fn your_layout_comes_before_the_shipped_one() {
        let folder = TemporaryFolder::new();
        folder.write("shipped/configs/default-modern/layout.json", "shipped");
        let finder = finder_in(&folder);
        let shipped = TextFile {
            path: folder
                .path()
                .join("shipped/configs/default-modern/layout.json"),
            text: Ok("shipped".into()),
        };
        assert_eq!(finder.read_layout_files(), std::slice::from_ref(&shipped));

        folder.write("setup/configs/test/layout.json", "not even JSON");
        let yours = TextFile {
            path: folder.path().join("setup/configs/test/layout.json"),
            text: Ok("not even JSON".into()),
        };
        assert_eq!(finder.read_layout_files(), [yours, shipped]);
    }

    #[test]
    fn a_layout_that_can_not_be_read_keeps_its_place() {
        let folder = TemporaryFolder::new();
        // A folder with the file's name.
        folder.write("setup/configs/test/layout.json/file", "");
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
        assert_eq!(found.config, None);
        assert_eq!(found.themes["dark"], std::slice::from_ref(&shipped));

        let before = finder.look_at_files([]);
        folder.write("setup/configs/test/config.json", "{}");
        let with_config = finder.look_at_files([]);
        assert_ne!(with_config.themes, before.themes);
        assert_eq!(with_config.settings, before.settings);
        folder.write("setup/configs/test/themes/dark.json", "yours");
        assert_ne!(finder.look_at_files([]).themes, with_config.themes);
        folder.write("setup/settings.json", r#"{ "config": "test" } "#);
        let with_settings = finder.look_at_files([]);
        assert_ne!(with_settings.settings, with_config.settings);

        let found = finder.read_theme_files();
        let config = file("setup/configs/test/config.json", "{}");
        assert_eq!(found.config, Some(config));
        let yours = file("setup/configs/test/themes/dark.json", "yours");
        assert_eq!(found.themes["dark"], [yours, shipped.clone()]);

        let found = finder.ignoring_your_files().read_theme_files();
        assert_eq!(found.config, None);
        assert_eq!(found.themes["dark"], [shipped]);
    }

    #[test]
    fn looking_again_shows_what_was_saved() {
        let folder = TemporaryFolder::new();
        let finder = finder_in(&folder);
        folder.write("shipped/configs/default-modern/layout.json", "{}");
        folder.write("setup/configs/test/mods/tabs/main.js", "one");
        folder.write("setup/configs/test/mods/notes/main.js", "one");
        let look = || finder.look_at_files(["tabs".into(), "notes".into(), "../x".into()]);
        let first = look();
        assert_eq!(look(), first);

        // The same size, and as quickly as possible.
        folder.write("setup/configs/test/mods/tabs/main.js", "two");
        let second = look();
        assert_ne!(second.mods["tabs"], first.mods["tabs"]);
        assert_eq!(second.mods["notes"], first.mods["notes"]);
        assert_eq!(second.layout, first.layout);

        folder.write("setup/configs/test/mods/notes/parts/row.js", "");
        folder.write("setup/configs/test/layout.json", "{}");
        let third = look();
        assert_ne!(third.mods["notes"], second.mods["notes"]);
        assert_ne!(third.layout, second.layout);

        // None of these change what a mod does.
        for file in [".main.js.swp", "README.md", "node_modules/x/index.js"] {
            folder.write(&format!("setup/configs/test/mods/tabs/{file}"), "");
        }
        assert_eq!(look(), third);

        fs::remove_dir_all(folder.path().join("setup/configs/test/mods/tabs")).unwrap();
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
        folder.write("shipped/configs/default-modern/layout.json", "the layout");
        folder.write("shipped/configs/default-modern/mods/tabs/mod.json", "a mod");
        folder.write("shipped/themes/light.json", "a theme");
        let in_the_app = r#"{ "$schema": "../../reference/schemas/mod.schema.json" }"#;
        folder.write("shipped/mods/tabs/mod.json", in_the_app);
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
        folder.write("setup/reference/app-mods/gone/main.js", "");
        folder.write("setup/types/mine.d.ts", "mine");
        write("new");
        let reference = |path: &str| folder.read(&format!("setup/reference/{path}"));
        assert_eq!(reference("api/core-tabs.d.ts"), "new");
        assert!(reference("component-library/index.js").ends_with("\nnew"));
        assert!(
            !folder
                .path()
                .join("setup/reference/defaults/layout.json")
                .exists()
        );
        assert_eq!(
            reference("configs/default-modern/layout.json"),
            "the layout"
        );
        assert_eq!(
            reference("configs/default-modern/mods/tabs/mod.json"),
            "a mod"
        );
        assert!(reference("schemas/config.schema.json").contains("theme"));
        assert_eq!(reference("defaults/themes/light.json"), "a theme");
        let in_a_config = r#"{ "$schema": "../../../../reference/schemas/mod.schema.json" }"#;
        assert_eq!(reference("app-mods/tabs/mod.json"), in_a_config);
        assert_eq!(reference("app-mods/tabs/parts/row.js"), "a row");
        assert!(reference("schemas/layout.schema.json").contains("floating"));
        // Git ignores all of it, also if your own file doesn't say so.
        assert!(reference(".gitignore").ends_with("\n*\n"));
        assert!(reference("AGENTS.md").contains("Never edit anything in this folder."));
        assert_eq!(reference("CLAUDE.md"), "@AGENTS.md\n");
        let mods = folder.path().join("setup/reference/app-mods");
        assert!(!mods.join("gone").exists() && !mods.join("blocker").exists());
        for name in ["tabs", "blocker"] {
            let link = |file: &str| reference(&format!("app-mod-links/{name}/{file}"));
            let used = format!("\"use\": \"core/{name}\"");
            assert!(link("mod.json").contains(&used));
            assert_eq!(link("AGENTS.md"), link("CLAUDE.md"));
            let can_be_changed = link("AGENTS.md").contains("cp -R reference/app-mods/tabs ");
            assert_eq!(can_be_changed, name == "tabs");
        }
        assert!(folder.read("setup/jsconfig.json").contains("checkJs"));
        assert_eq!(folder.read("setup/.gitignore"), "mine");
        assert_eq!(folder.read("setup/types/mine.d.ts"), "mine");
    }

    #[test]
    fn settings_choose_the_config_and_a_default_runs_from_the_app() {
        let folder = TemporaryFolder::new();
        folder.write("shipped/configs/default-modern/layout.json", "default");
        folder.write(
            "shipped/configs/default-modern/config.json",
            r#"{ "name": "Modern" }"#,
        );
        folder.write("setup/settings.json", "{}");
        let finder = finder_in(&folder);
        let config = finder.choose_config_from_settings().clone();
        assert_eq!(
            (&*config.name, &*config.title),
            ("default-modern", "Modern")
        );
        assert!(config.runs_from_the_app && config.problems.is_empty());
        let default = folder.path().join("shipped/configs/default-modern");
        assert_eq!(config.folder, default);
        let paths =
            |files: Vec<TextFile>| -> Vec<_> { files.into_iter().map(|it| it.path).collect() };
        let default_layout = default.join("layout.json");
        assert_eq!(
            paths(finder.read_layout_files()),
            std::slice::from_ref(&default_layout)
        );
        // Its mods are in the app, so they aren't yours.
        assert!(!finder.is_in_your_folder(&default.join("mods/tabs")));

        // It stays the same until the next start, also in clones.
        folder.write("setup/configs/mine/layout.json", "mine");
        folder.write(
            "setup/configs/mine/config.json",
            r#"{ "name": "My config" }"#,
        );
        folder.write(
            "setup/settings.json",
            r#"{ "config": "mine", "siteMods": {} }"#,
        );
        assert_eq!(
            finder.clone().choose_config_from_settings().name,
            "default-modern"
        );
        let named = finder.read_config_named_in_settings();
        assert_eq!((&*named.name, &*named.title), ("mine", "My config"));

        let finder = ModFinder::new(folder.path().join("setup"), folder.path().join("shipped"));
        let config = finder.choose_config_from_settings().clone();
        assert_eq!((&*config.name, &*config.title), ("mine", "My config"));
        assert!(!config.runs_from_the_app && config.warnings.is_empty());
        let mine = folder.path().join("setup/configs/mine");
        let layouts = [mine.join("layout.json"), default_layout];
        assert_eq!(paths(finder.read_layout_files()), layouts);
        assert!(finder.is_in_your_folder(&mine.join("mods/tabs")));
        let ignoring = finder.ignoring_your_files();
        assert_eq!(
            ignoring.choose_config_from_settings().name,
            "default-modern"
        );
    }

    #[test]
    fn every_config_that_can_be_chosen_is_listed() {
        let folder = TemporaryFolder::new();
        let default = "shipped/configs/default-modern/config.json";
        folder.write(default, r#"{ "name": "Modern" }"#);
        folder.write("setup/configs/work/config.json", r#"{ "name": "Work" }"#);
        // Those can't be chosen.
        folder.write("setup/configs/default-mine/layout.json", "");
        folder.write("setup/configs/.hidden/layout.json", "");
        let finder = finder_in(&folder);
        let listed = || -> Vec<_> {
            let configs = finder.list_configs().into_iter();
            configs
                .map(|it| (it.name, it.title, it.is_default))
                .collect()
        };
        let describe =
            |name: &str, title: &str, is_default| (name.to_string(), title.to_string(), is_default);
        let modern = describe("default-modern", "Modern", true);
        let test = describe("test", "test", false);
        let work = describe("work", "Work", false);
        assert_eq!(listed(), [test.clone(), work, modern.clone()]);

        // Live reload sees another name, and another config.
        let look = || finder.look_at_files([]);
        let before = look();
        folder.write("setup/configs/work/config.json", r#"{ "name": "Job" }"#);
        let renamed = look();
        assert_ne!(renamed, before);
        let job = describe("work", "Job", false);
        assert_eq!(listed(), [test, job, modern]);
        folder.write("setup/configs/new/layout.json", "");
        assert_ne!(look(), renamed);
    }

    #[test]
    fn naming_a_config_keeps_the_other_settings() {
        let folder = TemporaryFolder::new();
        let finder = finder_in(&folder);
        let file = "setup/settings.json";
        let never_on = r#""siteMods": { "neverOn": ["example.com"] }"#;
        folder.write(file, &format!(r#"{{ "config": "test", {never_on} }}"#));
        finder.name_config_in_settings("default-modern").unwrap();
        let settings: serde_json::Value = serde_json::from_str(&folder.read(file)).unwrap();
        let expected = serde_json::json!({
            "config": "default-modern",
            "siteMods": { "neverOn": ["example.com"] },
        });
        assert_eq!(settings, expected);

        // Nothing is written without a change, or after a mistake.
        for (settings, name, error) in [
            (r#"{"config":"test"}"#, "test", None),
            (r#"{"config":"test"}"#, "gone", Some("no configs/gone")),
            (r#"{ "config": "#, "test", Some("settings.json: EOF")),
        ] {
            folder.write(file, settings);
            let result = finder.name_config_in_settings(name);
            assert_eq!(folder.read(file), settings);
            match error {
                None => result.unwrap(),
                Some(error) => {
                    let found = result.unwrap_err().to_string();
                    assert!(found.contains(error), "{found}");
                }
            }
        }

        fs::remove_file(folder.path().join(file)).unwrap();
        finder.name_config_in_settings("test").unwrap();
        assert_eq!(finder.read_config_named_in_settings().name, "test");
        assert!(folder.read(file).contains("$schema"));
    }

    #[test]
    fn a_config_that_can_not_be_used_is_explained() {
        let folder = TemporaryFolder::new();
        folder.write("setup/configs/one/layout.json", "");
        folder.write("setup/configs/default-mine/layout.json", "");
        let named = |settings: &str| {
            folder.write("setup/settings.json", settings);
            let finder = ModFinder::new(folder.path().join("setup"), folder.path().join("shipped"));
            let named = finder.read_config_named_in_settings();
            (
                named.name,
                named.problems.join("\n"),
                named.warnings.join("\n"),
            )
        };
        for (settings, expected) in [
            (
                r#"{ "config": "nowhere" }"#,
                "there is no configs/nowhere. There are: default-mine, one, default-modern",
            ),
            (
                r#"{ "config": "../one" }"#,
                "must be the name of a folder in configs/",
            ),
            (
                r#"{ "config": 1 }"#,
                "\"config\" must be the name of a config",
            ),
            ("{", "settings.json: EOF while parsing"),
            (
                r#"{ "config": "default-mine" }"#,
                "configs/default-mine: no config in configs/ can have a name that starts with",
            ),
        ] {
            let (name, problems, _) = named(settings);
            assert_eq!(name, "default-modern");
            assert!(problems.contains(expected), "{problems}");
            assert_eq!(problems.matches("default-mine:").count(), 1, "{problems}");
        }
        let (name, problems, warnings) = named(r#"{ "config": "one", "theme": {}, "colour": 1 }"#);
        assert_eq!(name, "one");
        assert!(problems.contains("default-mine: no config"), "{problems}");
        let theme = "\"theme\" is ignored here. It is in the config's config.json now";
        assert!(warnings.contains(theme), "{warnings}");
        assert!(
            warnings.contains("there is no setting \"colour\""),
            "{warnings}"
        );
    }

    #[test]
    fn files_that_never_run_are_named() {
        let folder = TemporaryFolder::new();
        folder.write("shipped/configs/default-modern/layout.json", "default");
        let finder = finder_in(&folder);
        finder.write_reference_folder(&[], &[]).unwrap();
        assert_eq!(finder.find_files_that_never_run(), [""; 0]);
        folder.write("setup/mods/tabs/mod.json", GOOD);
        folder.write(
            "setup/reference/configs/default-modern/layout.json",
            "edited",
        );
        let found = finder.find_files_that_never_run().join("\n");
        for expected in [
            "setup/mods: the browser no longer reads this",
            "Move it into configs/test/mods",
            "default-modern/layout.json: an edit in reference/ never runs",
            "Edit configs/test instead",
        ] {
            assert!(found.contains(expected), "{found}");
        }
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
        folder.write("setup/configs/test/mods/yours/mod.json", &describe("data"));
        folder.write("setup/configs/test/mods/panel/mod.json", &describe("view"));
        folder.write("setup/configs/test/mods/broken/mod.json", "{");
        let link = r#"{ "use": "core/linked" }"#;
        folder.write("setup/configs/test/mods/linked/mod.json", link);
        folder.write("shipped/mods/linked/mod.json", &describe("data"));
        finder.describe_installed_mods_for_editors().unwrap();
        let types = folder.read("setup/reference/api/data-mods.d.ts");
        let linked = r#""linked": typeof import("../app-mods/linked/main.js").default;"#;
        assert!(types.contains(linked), "{types}");
        assert!(!types.contains("broken"), "{types}");
        let yours = r#""yours": typeof import("../../configs/test/mods/yours/main.js").default;"#;
        assert!(types.contains(yours), "{types}");
        assert!(!types.contains("panel"), "{types}");
        let actions = folder.read("setup/reference/api/actions.d.ts");
        for expected in [
            r#""yours": ActionsOfDataMod<typeof import("../../configs/test/mods/yours/main.js").default>;"#,
            r#""panel": ActionsOfViewMod<typeof import("../../configs/test/mods/panel/main.js").default>;"#,
        ] {
            assert!(actions.contains(expected), "{actions}");
        }
    }
}
