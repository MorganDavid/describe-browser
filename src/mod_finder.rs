//! Finds the config in use, and in it the folders of mods, and the text of `layout.json`,
//! `shortcuts.json`, `config.json` and themes. A mod may be a link to one in the app, which also
//! has shortcuts, themes and the templates that new configs are copied from. Also reads
//! `settings.json`, at the top of the setup folder. Nothing else knows where they live, or how
//! `mod.json` is read. See plans/22-configs-plan.md.

mod configs_from_templates;
mod permissions_of_mods;
mod reference_folder;
mod skills_for_agents;

use anyhow::{Context as _, Result, anyhow, bail, ensure};
use configs_from_templates::copy_template_into_configs;
use permissions_of_mods::read_permissions_of_mod;
pub use permissions_of_mods::{
    PermissionOfMod, PermissionsOfMod, WebsiteThatModMayUse, WebsitesToShowImagesFrom,
};
use reference_folder::{ReferenceFolder, remove_old_types};
pub use skills_for_agents::{
    FOLDER_OF_SKILLS_FOR_AGENTS, SkillForAgents, read_skills_for_agents,
};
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
const GIT_IGNORE: &str = "# Describe writes these again at every start.\n\
                          /jsconfig.json\n/AGENTS.md\n/CLAUDE.md\n/SKILL.md\n";

/// Inside the program, so that the guide is always about this version of it.
const MOD_WRITING_SKILL: &str = include_str!("../.claude/skills/change-mod-writing/SKILL.md");
/// The index of everything that an agent should or can read.
const INSTRUCTIONS_FOR_AGENTS: &str = include_str!("mod_finder/index_for_agents.md");
/// Claude Code reads this file, and not `AGENTS.md`.
const INSTRUCTIONS_FOR_CLAUDE: &str = "@AGENTS.md\n@AGENTS.user.md\n";
/// Only a start. The file is the user's.
const PLACE_FOR_INSTRUCTIONS_OF_THE_USER: &str = "\
<!-- Optional. Write your own instructions for agents here. Describe never changes this file. -->
";

/// Where terminals start, in the browser's data folder.
const SCRATCHPAD_FOLDER: &str = "scratchpad";
const INSTRUCTIONS_IN_SCRATCHPAD: &str = include_str!("mod_finder/instructions_in_scratchpad.md");
/// In those instructions, where the path of the setup folder goes.
const PLACE_FOR_THE_SETUP_FOLDER: &str = "{setup_folder}";

/// In your home folder.
const USUAL_SETUP_FOLDER: &str = ".config/describe-browser";
/// The same as in macos/Info.plist. Your data is kept under this name, so changing it
/// loses everything.
const BUNDLE_ID: &str = "com.describebrowser.browser";

/// The files whose changes matter to a running mod.
const WATCHED_FILE_TYPES: [&str; 3] = ["js", "mjs", "json"];
/// Looking at a mod's files stops here, so that a link to some huge folder can't
/// slow the browser down.
const MOST_WATCHED_FILES: usize = 2000;
/// Site mods may have many more files, and all of them matter. So do all images.
const MOST_WATCHED_FILES_OF_ANY_TYPE: usize = 10_000;
const DEEPEST_WATCHED_FOLDER: usize = 8;

/// What a new config can be copied from. A copy of each is in `reference/templates/`.
const TEMPLATES: [&str; 3] = ["vertical-tabs", "horizontal-tabs", "windows-98"];
/// The templates that a new user chooses from, on the first start screen. The others are only
/// in the menu, for people who know the browser already.
const TEMPLATES_FOR_NEW_USERS: [&str; 2] = ["vertical-tabs", "horizontal-tabs"];
/// Runs from the app, as it ships, when your files are ignored or name no config.
const TEMPLATE_THAT_RUNS_WITHOUT_A_CONFIG: &str = "horizontal-tabs";

/// The browser's own actions start with this, such as in `shortcuts.json`. So no mod can
/// have it as its name.
pub const NAME_OF_THE_BROWSER: &str = "browser";
/// What the actions of terminals in the layout start with, such as `terminal.giveKeyboard`.
pub const NAME_OF_TERMINALS: &str = "terminal";

/// A config has `mods/`, `themes/`, `shortcuts.json`, `layout.json` and `config.json`. The app's
/// folder has the first three, for every config, and `templates/`, which are configs. Every clone
/// uses the same config, which is chosen once.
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
    /// The name of its folder, which is what `settings.json` says. Or of a template.
    pub name: String,
    /// What people call it: the `name` in its `config.json`, or else the name of its folder.
    pub title: String,
    pub folder: PathBuf,
    /// Whether it is a template in the app, because there is no other config to use. It can't
    /// be edited.
    pub runs_from_the_app: bool,
    /// Why the config that `settings.json` names isn't used, or why that file can't be read.
    pub problems: Vec<String>,
    /// About what `settings.json` has that is ignored.
    pub warnings: Vec<String>,
}

/// Which config `settings.json` names now. Only the one chosen at the start runs.
#[derive(Clone, Debug, PartialEq)]
pub struct ConfigNamedInSettings {
    /// That of a template if `runs_from_the_app`.
    pub name: String,
    /// What people call it.
    pub title: String,
    /// Whether none is named that can be used, so that a template would run from the app.
    pub runs_from_the_app: bool,
    /// Why the one named can't be used.
    pub problems: Vec<String>,
    /// About what `settings.json` has that is ignored.
    pub warnings: Vec<String>,
}

/// A config or a template that the user can choose.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListedConfig {
    /// Of a config, what `settings.json` says to use it. Of a template, what
    /// [`ModFinder::create_config_from_template`] takes.
    pub name: String,
    /// What people call it. Two configs may have the same one.
    pub title: String,
    /// What it looks like, in a sentence. Empty if its `config.json` doesn't say.
    pub description: String,
}

/// Such as `layout.json`. Whether it makes sense hasn't been looked at.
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
    /// The config's `layout.json`.
    pub layout: FileStamps,
    /// Every copy of `shortcuts.json`.
    pub shortcuts: FileStamps,
    /// The config's `config.json`, and every copy of every theme.
    pub themes: FileStamps,
    /// Every file in `images/` of the config.
    pub images: FileStamps,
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
    /// makes sense. Empty for other mods, whose [`ModCode`] has theirs.
    pub permissions: Vec<String>,
    /// Of a site mod, from `commandsOnThisMac`: each name it asks with, and the program, as
    /// they are written. Nobody has looked at them yet. Other mods have none.
    pub commands_on_this_mac: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ModCode {
    /// Relative to the mod's folder.
    pub entry_file: String,
    /// The version of the core API it was written for.
    pub core_version: String,
    pub permissions: PermissionsOfMod,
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
    /// Whether it runs, or would if nothing was wrong with it.
    pub is_enabled: bool,
    /// `None` if its `mod.json` doesn't make sense.
    pub what_it_may_do: Option<WhatModMayDo>,
}

/// From a mod's own files. It isn't about drawing and keeping data, which need no permission.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WhatModMayDo {
    /// Of a view or data mod.
    WithPermissions(PermissionsOfMod),
    /// Of a site mod.
    OnWebsites {
        /// `None` if its files have a mistake. Then it doesn't run.
        runs_on: Option<WhereSiteModRuns>,
        /// From `commandsOnThisMac`, each once. It can only ask the user to run one.
        programs: BTreeSet<String>,
    },
}

/// Which websites a site mod can read and change.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WhereSiteModRuns {
    pub is_every_website: bool,
    /// Their names, such as `example.com`, also if it only runs on a part of one, or on its
    /// subdomains too. Without those that stand for every website.
    pub websites: BTreeSet<String>,
    /// Whether it can block what any website loads, also where it doesn't run.
    pub can_block_on_every_website: bool,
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
    /// Only in a link to an app mod, which has nothing else but `enabled`.
    r#use: Option<String>,
    /// `false` turns the mod off in this config.
    enabled: Option<bool>,
    title: Option<String>,
    description: Option<String>,
    r#type: Option<ModKind>,
    entry: Option<String>,
    core: Option<String>,
    #[serde(default)]
    permissions: serde_json::Value,
    /// Only in a site mod: the programs on this Mac it may ask to run, by the names it asks with.
    #[serde(default, rename = "commandsOnThisMac")]
    commands_on_this_mac: serde_json::Value,
    /// Only in a view or data mod.
    #[serde(default, rename = "websitesThisModMayFetchFrom")]
    websites_this_mod_may_fetch_from: serde_json::Value,
    /// Only in a view mod.
    #[serde(default, rename = "websitesThisModMayShowImagesFrom")]
    websites_this_mod_may_show_images_from: serde_json::Value,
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

    /// Finds only what is shipped, for when your mods are broken: a template, and no
    /// `settings.json`. Your files stay as they are, and your data is the same.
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

    /// Whether this is a new user, who has to choose a template first.
    pub fn has_no_config_yet(&self) -> bool {
        let settings = self.setup_folder.join("settings.json");
        !self.ignores_your_files
            && fs::symlink_metadata(settings).is_err()
            && self.list_your_configs().is_empty()
    }

    /// What a new config can be copied from, in Mods → New Config from Template. A template with
    /// `"inNewConfigFromTemplateMenu": false` in its `config.json` isn't there. It is still in `reference/`,
    /// so that an agent can copy from it.
    pub fn list_templates(&self) -> Vec<ListedConfig> {
        let is_in_menu = |name: &&str| {
            is_template_in_new_config_from_template_menu(&self.find_template_folder(name))
        };
        let templates: Vec<&str> = TEMPLATES
            .into_iter()
            .filter(|name| is_in_menu(name))
            .collect();
        self.describe_templates(&templates)
    }

    /// What a new user can choose from, on the first start screen. Fewer than
    /// [`Self::list_templates`].
    pub fn list_templates_for_new_users(&self) -> Vec<ListedConfig> {
        self.describe_templates(&TEMPLATES_FOR_NEW_USERS)
    }

    fn describe_templates(&self, templates: &[&str]) -> Vec<ListedConfig> {
        let describe = |name: &&str| describe_config(&self.find_template_folder(name), name);
        templates.iter().map(describe).collect()
    }

    /// Copies a template to `configs/my-config/`, or `my-config-2` if that is there, and names
    /// the copy in `settings.json`, for the next start. Copies nothing if that file has a
    /// mistake.
    pub fn create_config_from_template(&self, template: &str) -> Result<()> {
        ensure!(
            TEMPLATES.contains(&template),
            "there is no template \"{template}\""
        );
        self.read_settings_to_change()?;
        let configs = self.setup_folder.join("configs");
        let name = copy_template_into_configs(&configs, &self.find_template_folder(template))?;
        self.name_config_in_settings(&name)
    }

    /// Chooses the config that `settings.json` names, the first time anything asks. After that
    /// it stays the same, also in every clone, until the browser starts again.
    pub fn choose_config_from_settings(&self) -> &ConfigInUse {
        self.config_in_use.get_or_init(|| {
            let named = self.read_config_named_in_settings();
            ConfigInUse {
                folder: match named.runs_from_the_app {
                    true => self.find_template_folder(&named.name),
                    false => self.find_config_folder(&named.name),
                },
                name: named.name,
                title: named.title,
                runs_from_the_app: named.runs_from_the_app,
                problems: named.problems,
                warnings: named.warnings,
            }
        })
    }

    /// Which config `settings.json` names now, whatever runs. Without your files, or if it names
    /// none that can be used, the template that runs instead.
    pub fn read_config_named_in_settings(&self) -> ConfigNamedInSettings {
        let settings = self.read_settings_file();
        let (name, mut problems, warnings) = match &settings {
            None => (None, Vec::new(), Vec::new()),
            Some(file) => read_config_in_settings(file),
        };
        let path = self.setup_folder.join("settings.json");
        let name = name.filter(|name| match self.check_config_name(name) {
            Ok(()) => true,
            Err(problem) => {
                problems.push(format!("{}: {problem}", path.display()));
                false
            }
        });
        if name.is_none() && problems.is_empty() && !self.ignores_your_files {
            problems.push(format!(
                "{} names no \"config\". {}",
                path.display(),
                self.say_which_configs_there_are()
            ));
        }
        let (name, runs_from_the_app, folder) = match name {
            Some(name) => {
                let folder = self.find_config_folder(&name);
                (name, false, folder)
            }
            None => {
                let template = TEMPLATE_THAT_RUNS_WITHOUT_A_CONFIG;
                (template.into(), true, self.find_template_folder(template))
            }
        };
        ConfigNamedInSettings {
            title: describe_config(&folder, &name).title,
            name,
            runs_from_the_app,
            problems,
            warnings,
        }
    }

    fn check_config_name(&self, name: &str) -> Result<(), String> {
        if !is_mod_name(name) {
            return Err(format!(
                "\"config\" must be the name of a folder in configs/, not {name:?}"
            ));
        }
        if !self.find_config_folder(name).is_dir() {
            return Err(format!(
                "there is no configs/{name}. {}",
                self.say_which_configs_there_are()
            ));
        }
        Ok(())
    }

    fn say_which_configs_there_are(&self) -> String {
        match &*self.list_your_configs().join(", ") {
            "" => "To make one, choose Mods → New Config from Template, and a template".into(),
            names => format!("There are: {names}"),
        }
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

    /// Every config that can be chosen, by name.
    pub fn list_configs(&self) -> Vec<ListedConfig> {
        let names = self.list_your_configs().into_iter();
        names
            .map(|name| describe_config(&self.find_config_folder(&name), &name))
            .collect()
    }

    /// Names this config in `settings.json`, for the next start. Everything else in there
    /// stays. Changes nothing if the config can't be used, or if the file has a mistake.
    pub fn name_config_in_settings(&self, name: &str) -> Result<()> {
        self.check_config_name(name).map_err(anyhow::Error::msg)?;
        let mut settings = self.read_settings_to_change()?;
        let before = settings.insert("config".into(), name.into());
        if before.as_ref().and_then(|before| before.as_str()) == Some(name) {
            return Ok(());
        }
        let settings = serde_json::to_string_pretty(&settings)?;
        write_file(
            &self.setup_folder.join("settings.json"),
            &format!("{settings}\n"),
        )
    }

    /// What is in `settings.json`, or a new one. Fails if it has a mistake, or the rest of it
    /// would be lost. Also when your files are ignored.
    fn read_settings_to_change(&self) -> Result<serde_json::Map<String, serde_json::Value>> {
        let path = self.setup_folder.join("settings.json");
        match read_file_if_there(path.clone()) {
            None => Ok(serde_json::Map::from_iter([(
                "$schema".to_string(),
                "./reference/schemas/settings.schema.json".into(),
            )])),
            Some(file) => file
                .text
                .and_then(|text| serde_json::from_str(&text).map_err(|error| error.to_string()))
                .map_err(|error| anyhow!("{}: {error}", path.display())),
        }
    }

    fn find_config_folder(&self, name: &str) -> PathBuf {
        self.setup_folder.join("configs").join(name)
    }

    fn find_template_folder(&self, name: &str) -> PathBuf {
        self.shipped_folder.join("templates").join(name)
    }

    /// The folder of the config in use.
    fn config_folder(&self) -> &Path {
        &self.choose_config_from_settings().folder
    }

    /// The config's. Says why if there is none.
    pub fn read_layout_file(&self) -> TextFile {
        read_text_file(self.config_folder().join("layout.json"))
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

    /// Where the config in use has pictures of its own. It may not be there.
    pub fn images_folder(&self) -> PathBuf {
        self.config_folder().join("images")
    }

    /// What is in the setup folder but never runs, in words for people: files at the top,
    /// where they were before there were configs, and edits to the copies of templates in
    /// `reference/`.
    pub fn find_files_that_never_run(&self) -> Vec<String> {
        let config = self.choose_config_from_settings();
        let where_to_edit = match config.runs_from_the_app {
            false => format!("configs/{}", config.name),
            true => "a config of your own, as \"Configs\" in AGENTS.md says".into(),
        };
        let mut found = Vec::new();
        for name in ["mods", "themes", "layout.json", "shortcuts.json"] {
            let path = self.setup_folder.join(name);
            if fs::symlink_metadata(&path).is_ok() {
                let where_to_move = match config.runs_from_the_app {
                    false => format!("{where_to_edit}/{name}"),
                    true => where_to_edit.clone(),
                };
                found.push(format!(
                    "{}: the browser no longer reads this at the top of the setup folder, only in \
                     the config in use. Move it into {where_to_move}",
                    path.display()
                ));
            }
        }
        let reference = self.reference_folder();
        for template in TEMPLATES {
            let original = self.find_template_folder(template);
            if let Some(edited) = reference.find_edit_of_template(&original, template) {
                found.push(format!(
                    "{}: an edit in reference/ never runs. The browser writes that folder again at \
                     every start. Edit {where_to_edit} instead",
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

    /// The ID of every mod that has a folder in the config, also of those that are turned off or
    /// can't be used.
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

    /// What to call each installed mod, what it does and what it may do, in the order of their
    /// IDs. Also if its code doesn't work. `find_where_site_mod_runs` understands the manifest
    /// of a site mod, or returns `None` if it has a mistake.
    pub fn describe_installed_mods(
        &self,
        find_where_site_mod_runs: impl Fn(&FoundMod) -> Option<WhereSiteModRuns>,
    ) -> Vec<InstalledMod> {
        let describe = |id: String| {
            let found_mod = self.read_mod(&id).ok();
            let kind = found_mod.as_ref().map(|found_mod| found_mod.kind);
            let what_it_may_do = found_mod.as_ref().map(|found_mod| match &found_mod.code {
                Some(code) => WhatModMayDo::WithPermissions(code.permissions.clone()),
                None => WhatModMayDo::OnWebsites {
                    runs_on: find_where_site_mod_runs(found_mod),
                    programs: found_mod.commands_on_this_mac.values().cloned().collect(),
                },
            });
            let (title, description) = found_mod
                .map(|found_mod| (found_mod.title, found_mod.description))
                .unwrap_or_default();
            InstalledMod {
                title: title.unwrap_or_else(|| id.clone()),
                description: description.unwrap_or_default(),
                kind,
                is_enabled: !self.is_turned_off(&id),
                what_it_may_do,
                id,
            }
        };
        self.list_mods().into_iter().map(describe).collect()
    }

    /// A mod of the config in use. If its folder there is only a link, the mod in the app.
    pub fn find_mod(&self, mod_id: &str) -> Result<FoundMod, ModFailure> {
        let found = match self.is_turned_off(mod_id) {
            true => Err(anyhow!(say_it_is_turned_off(mod_id))),
            false => self.read_mod(mod_id),
        };
        found.map_err(|error| ModFailure {
            mod_id: mod_id.into(),
            message: format!("{error:#}"),
        })
    }

    /// Whether a file of code of this view mod has `word` in it, such as the name of a
    /// component. It only reads the files, so it doesn't know whether that code runs. False for
    /// a mod that is turned off, or isn't there.
    pub fn does_code_of_view_mod_mention(&self, mod_id: &str, word: &str) -> bool {
        let found = self.find_mod(mod_id);
        found.is_ok_and(|found| {
            found.kind == ModKind::View && does_code_in_folder_mention(&found.folder, word)
        })
    }

    /// Whether the config says that this mod is off. Then nothing of it runs or is on screen.
    pub fn is_turned_off(&self, mod_id: &str) -> bool {
        is_mod_name(mod_id)
            && read_description_file(&self.mods_folder().join(mod_id))
                .is_ok_and(|description| description.enabled == Some(false))
    }

    /// Also if it is turned off.
    fn read_mod(&self, mod_id: &str) -> Result<FoundMod> {
        if !is_mod_name(mod_id) {
            bail!("not a mod's name. It should be the name of a folder in \"mods\"");
        }
        // `list_mods` leaves these out, so Mods → Show All Mods… couldn't say what it may do.
        if mod_id.starts_with('.') {
            bail!("the folder of a mod can't start with a dot. Give its folder another name");
        }
        if mod_id == NAME_OF_THE_BROWSER || mod_id == NAME_OF_TERMINALS {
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
        seen.layout
            .add_file(self.config_folder().join("layout.json"));
        for folder in self.folders_to_search() {
            seen.shortcuts.add_file(folder.join("shortcuts.json"));
            seen.themes.add_folder(&folder.join("themes"), 0);
        }
        seen.themes
            .add_file(self.config_folder().join("config.json"));
        seen.images.add_every_file_in(&self.images_folder());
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
            &TEMPLATES,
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

    /// Makes `scratchpad/` in the browser's data folder, where terminals start, and tells agents
    /// there that they are inside the browser, and where your setup folder is. Not in the setup
    /// folder, because agents also read the instructions of the folders above them. Replaces only
    /// its own instructions. Returns the folder.
    pub fn write_scratchpad_folder(&self, data_folder: &Path) -> Result<PathBuf> {
        let folder = data_folder.join(SCRATCHPAD_FOLDER);
        fs::create_dir_all(&folder)
            .with_context(|| format!("could not create {}", folder.display()))?;
        write_file_if_different(&folder.join("CLAUDE.md"), "@AGENTS.md\n")?;
        let setup_folder = self.setup_folder.display().to_string();
        let instructions =
            INSTRUCTIONS_IN_SCRATCHPAD.replace(PLACE_FOR_THE_SETUP_FOLDER, &setup_folder);
        write_file_if_different(&folder.join("AGENTS.md"), &instructions)?;
        Ok(folder)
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
        // Only the config in use is checked. A template in the app isn't in the setup folder.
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
            "// Written by Describe. Every installed data mod, and what it offers.\n\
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
            "// Written by Describe. What every installed mod can do when asked.\n\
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
            let found_mod = self.read_mod(&mod_id).ok()?;
            // Relative, so that the folder can be moved. A template that runs is in the app, so
            // its copy in `reference/` stands in for it.
            let config = self.choose_config_from_settings();
            let is_the_configs = found_mod.folder.starts_with(&config.folder);
            let mods = match (is_the_configs, config.runs_from_the_app) {
                (true, false) => format!("../../configs/{}/mods", config.name),
                (true, true) => format!("../templates/{}/mods", config.name),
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

/// For the window and `check`.
pub fn say_it_is_turned_off(mod_id: &str) -> String {
    format!("\"{mod_id}\" is turned off. To turn it on, take `\"enabled\": false` out of its mod.json")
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
    /// Of any type. Doesn't follow links to folders, because a site mod can't have any.
    fn add_every_file_in(&mut self, folder: &Path) {
        let mut folders = vec![folder.to_path_buf()];
        while let Some(folder) = folders.pop() {
            let entries = fs::read_dir(folder).into_iter().flatten().flatten();
            let mut paths: Vec<_> = entries.map(|entry| entry.path()).collect();
            paths.sort();
            for path in paths {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                let is_folder = fs::symlink_metadata(&path).is_ok_and(|details| details.is_dir());
                if name.starts_with('.') {
                    continue;
                } else if self.0.len() >= MOST_WATCHED_FILES_OF_ANY_TYPE {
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
            "$schema" | "config" | "siteMods" | "tabs" => {}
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
            let problem = format!("{path}: \"config\" must be the name of a folder in configs/.");
            (None, vec![problem], warnings)
        }
    }
}

/// From its `config.json`, or else by the name of its folder.
/// `"inNewConfigFromTemplateMenu"` of a template's `config.json`, which is only read for the app's own
/// templates. Without it, a template is in the menu.
fn is_template_in_new_config_from_template_menu(folder: &Path) -> bool {
    let text = fs::read_to_string(folder.join("config.json")).unwrap_or_default();
    let config: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
    config["inNewConfigFromTemplateMenu"].as_bool() != Some(false)
}

fn describe_config(folder: &Path, name: &str) -> ListedConfig {
    let text = fs::read_to_string(folder.join("config.json")).unwrap_or_default();
    let config: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
    let read = |setting: &str| config[setting].as_str().unwrap_or_default().trim();
    ListedConfig {
        name: name.into(),
        title: match read("name") {
            "" => name.into(),
            title => title.into(),
        },
        description: read("description").into(),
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
        || !description.permissions.is_null()
        || !description.websites_this_mod_may_fetch_from.is_null()
        || !description.websites_this_mod_may_show_images_from.is_null();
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
        ModKind::Site => (None, read_permissions_of_site_mod(&description)),
        ModKind::View | ModKind::Data => {
            (Some(read_mod_code(&description, kind)), Ok(Vec::new()))
        },
    };
    let commands_on_this_mac = read_commands_on_this_mac(&description, kind);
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
        commands_on_this_mac: commands_on_this_mac
            .with_context(|| path.display().to_string())?,
    })
}

fn read_commands_on_this_mac(
    description: &ModDescriptionFile,
    kind: ModKind,
) -> Result<BTreeMap<String, String>> {
    let commands = &description.commands_on_this_mac;
    if commands.is_null() {
        return Ok(BTreeMap::new());
    }
    if kind != ModKind::Site {
        bail!("only a site mod has \"commandsOnThisMac\"");
    }
    BTreeMap::deserialize(commands).context(
        "\"commandsOnThisMac\" must be an object of names and programs, such as \
         { \"openInZed\": \"zed\" }",
    )
}

fn read_mod_code(description: &ModDescriptionFile, kind: ModKind) -> Result<ModCode> {
    let entry_file = description.entry.clone();
    let entry_file = entry_file.context("missing field `entry`")?;
    let core_version = description.core.clone();
    let core_version = core_version.context("missing field `core`")?;
    let is_inside_folder = Path::new(&entry_file)
        .components()
        .all(|part| matches!(part, Component::Normal(_)));
    if entry_file.is_empty() || !is_inside_folder {
        bail!("\"entry\" must be a file in the mod's own folder");
    }
    if kind == ModKind::Data && !description.websites_this_mod_may_show_images_from.is_null() {
        bail!(
            "a data mod has no \"websitesThisModMayShowImagesFrom\", because it draws nothing. Put it \
             in the view mod that shows the images"
        );
    }
    Ok(ModCode {
        entry_file,
        core_version,
        permissions: read_permissions_of_mod(
            &description.permissions,
            &description.websites_this_mod_may_fetch_from,
            &description.websites_this_mod_may_show_images_from,
        )?,
    })
}

fn read_permissions_of_site_mod(description: &ModDescriptionFile) -> Result<Vec<String>> {
    if description.entry.is_some() || description.core.is_some() {
        bail!(
            "a site mod has no \"entry\" or \"core\". Its {MANIFEST_OF_SITE_MODS} names its files"
        );
    }
    if !description.websites_this_mod_may_fetch_from.is_null() {
        bail!(
            "a site mod has no \"websitesThisModMayFetchFrom\". It fetches from the websites in \
             its {MANIFEST_OF_SITE_MODS}"
        );
    }
    if !description.websites_this_mod_may_show_images_from.is_null() {
        bail!(
            "a site mod has no \"websitesThisModMayShowImagesFrom\", because it changes pages, which \
             load their own images"
        );
    }
    match &description.permissions {
        serde_json::Value::Null => Ok(Vec::new()),
        permissions => Vec::deserialize(permissions)
            .context("\"permissions\" must be a list, such as [\"site:access:all\"]"),
    }
}

/// Also in its folders, apart from `node_modules`.
fn does_code_in_folder_mention(folder: &Path, word: &str) -> bool {
    let Ok(entries) = fs::read_dir(folder) else {
        return false;
    };
    entries.flatten().any(|entry| {
        let path = entry.path();
        let is_code = path.extension().is_some_and(|extension| {
            ["js", "mjs", "jsx", "ts", "tsx"]
                .iter()
                .any(|code| extension == *code)
        });
        if path.is_dir() {
            entry.file_name() != "node_modules" && does_code_in_folder_mention(&path, word)
        } else {
            is_code && fs::read_to_string(&path).is_ok_and(|code| code.contains(word))
        }
    })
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
            (
                "site",
                r#"{ "type": "site", "title": "Site", "enabled": false }"#.into(),
            ),
        ] {
            let path = format!("setup/configs/test/mods/{path}/mod.json");
            folder.write(&path, &description);
        }
        let in_the_app = describe("data", r#", "title": "In the app""#);
        for name in ["linked", "not-linked"] {
            folder.write(&format!("shipped/mods/{name}/mod.json"), &in_the_app);
        }
        let finder = finder_in(&folder);
        let mods = finder.describe_installed_mods(|_| None).into_iter();
        let described: Vec<_> = mods
            .inspect(|it| assert_eq!(it.is_enabled, it.id != "site"))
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
                permissions: PermissionsOfMod::default(),
            }),
            permissions: Vec::new(),
            commands_on_this_mac: BTreeMap::new(),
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
    fn a_mod_can_be_turned_off_and_on() {
        let folder = TemporaryFolder::new();
        let in_the_app = r#"{ "type": "data", "entry": "main.js", "core": "1" }"#;
        folder.write("shipped/mods/linked/mod.json", in_the_app);
        let mods = "setup/configs/test/mods";
        let link = "{\n  \"$schema\": \"x\",\n  \"use\": \"core/linked\"\n}\n";
        folder.write(&format!("{mods}/linked/mod.json"), link);
        folder.write(&format!("{mods}/mine/mod.json"), GOOD);
        let finder = finder_in(&folder);
        for mod_id in ["linked", "mine"] {
            let file = format!("{mods}/{mod_id}/mod.json");
            let on = folder.read(&file);
            folder.write(&file, &on.replacen('{', "{ \"enabled\": false,", 1));
            assert!(finder.is_turned_off(mod_id));
            let failure = finder.find_mod(mod_id).unwrap_err();
            assert!(failure.message.contains("is turned off"), "{failure}");
            folder.write(&file, &on);
            assert!(finder.find_mod(mod_id).is_ok());
        }
    }

    #[test]
    fn a_mod_in_a_folder_that_starts_with_a_dot_is_refused_because_the_list_of_mods_leaves_it_out()
    {
        let folder = TemporaryFolder::new();
        folder.write("setup/configs/test/mods/.hidden/mod.json", GOOD);
        let finder = finder_in(&folder);
        assert!(!finder.list_mods().contains(".hidden"));
        let failure = finder.find_mod(".hidden").unwrap_err();
        assert!(failure.message.contains("can't start with a dot"), "{failure}");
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
    fn the_layout_is_the_one_of_the_config() {
        let folder = TemporaryFolder::new();
        folder.write("shipped/templates/horizontal-tabs/layout.json", "template");
        let finder = finder_in(&folder);
        let missing = finder.read_layout_file();
        let path = folder.path().join("setup/configs/test/layout.json");
        assert_eq!(missing.path, path);
        assert!(missing.text.unwrap_err().contains("could not be read"));

        folder.write("setup/configs/test/layout.json", "not even JSON");
        let text = Ok("not even JSON".into());
        assert_eq!(finder.read_layout_file(), TextFile { path, text });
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

        folder.write("setup/configs/test/images/buttons/back.png", "");
        let with_image = finder.look_at_files([]);
        assert_ne!(with_image.images, with_settings.images);
        assert_eq!(with_image.themes, with_settings.themes);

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
        folder.write("setup/configs/test/layout.json", "{}");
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
            Path::new("/Users/someone/.config/describe-browser")
        );
        assert_eq!(choose(Some(folder.path().into())).unwrap(), folder.path());
        assert!(choose(Some("/no/such/folder".into())).is_err());
    }

    #[test]
    fn every_setup_has_data_of_its_own() {
        let folder = TemporaryFolder::new();
        for path in [".config/describe-browser/x", "other/x"] {
            folder.write(path, "");
        }
        let home = folder.path();
        let choose = |setup: &str| choose_data_folder(home, &home.join(setup));
        let usual = home.join("Library/Application Support/com.describebrowser.browser");
        assert_eq!(choose(".config/describe-browser"), usual);
        assert_eq!(choose("other/../.config/describe-browser/"), usual);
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
        folder.write("shipped/templates/vertical-tabs/layout.json", "the layout");
        folder.write(
            "shipped/templates/vertical-tabs/mods/tabs/mod.json",
            "a mod",
        );
        folder.write("shipped/themes/light.json", "a theme");
        folder.write("shipped/example-mods/music/README.md", "an example");
        folder.write("shipped/example-mods/music/mods/player/main.js", "a player");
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
        folder.write("setup/reference/configs/default-modern/layout.json", "old");
        folder.write("setup/reference/example-mods/gone/README.md", "old");
        folder.write("setup/types/mine.d.ts", "mine");
        write("new");
        let reference = |path: &str| folder.read(&format!("setup/reference/{path}"));
        assert_eq!(reference("api/core-tabs.d.ts"), "new");
        assert!(reference("component-library/index.js").ends_with("\nnew"));
        assert!(!folder.path().join("setup/reference/configs").exists());
        assert_eq!(
            reference("templates/vertical-tabs/layout.json"),
            "the layout"
        );
        assert_eq!(
            reference("templates/vertical-tabs/mods/tabs/mod.json"),
            "a mod"
        );
        assert_eq!(reference("example-mods/music/README.md"), "an example");
        assert_eq!(
            reference("example-mods/music/mods/player/main.js"),
            "a player"
        );
        let old_example = folder.path().join("setup/reference/example-mods/gone");
        assert!(!old_example.exists());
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
        assert!(
            reference("adding-or-building-site-mods.md")
                .contains("name: change-site-mod-finding\n")
        );
        for guide in [MOD_WRITING_SKILL, INSTRUCTIONS_FOR_AGENTS] {
            assert!(guide.contains("`reference/adding-or-building-site-mods.md`"));
            assert!(guide.contains("`reference/site-mod-commands.d.ts`"));
        }
        assert!(reference("site-mod-commands.d.ts").contains("function sendNativeMessage("));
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
    fn settings_choose_the_config_and_without_one_a_template_runs() {
        let folder = TemporaryFolder::new();
        let template = "shipped/templates/horizontal-tabs";
        folder.write(&format!("{template}/layout.json"), "template");
        folder.write(
            &format!("{template}/config.json"),
            r#"{ "name": "Horizontal" }"#,
        );
        folder.write("setup/settings.json", "{}");
        let finder = finder_in(&folder);
        let config = finder.choose_config_from_settings().clone();
        assert_eq!(
            (&*config.name, &*config.title),
            ("horizontal-tabs", "Horizontal")
        );
        assert!(config.runs_from_the_app);
        assert!(config.problems[0].contains("names no \"config\". There are: test"));
        assert_eq!(config.folder, folder.path().join(template));
        assert_eq!(finder.read_layout_file().text, Ok("template".into()));
        // Its mods are in the app, so they aren't yours.
        assert!(!finder.is_in_your_folder(&config.folder.join("mods/tabs")));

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
        let in_a_clone = finder.clone().choose_config_from_settings().name.clone();
        assert_eq!(in_a_clone, "horizontal-tabs");
        let named = finder.read_config_named_in_settings();
        assert_eq!((&*named.name, &*named.title), ("mine", "My config"));
        assert!(!named.runs_from_the_app);

        let finder = ModFinder::new(folder.path().join("setup"), folder.path().join("shipped"));
        let config = finder.choose_config_from_settings().clone();
        assert_eq!((&*config.name, &*config.title), ("mine", "My config"));
        assert!(!config.runs_from_the_app && config.warnings.is_empty());
        assert_eq!(finder.read_layout_file().text, Ok("mine".into()));
        let mine = folder.path().join("setup/configs/mine");
        assert!(finder.is_in_your_folder(&mine.join("mods/tabs")));
        let ignoring = finder.ignoring_your_files();
        let config = ignoring.choose_config_from_settings();
        assert!(config.runs_from_the_app && config.problems.is_empty());
    }

    #[test]
    fn every_config_that_can_be_chosen_is_listed() {
        let folder = TemporaryFolder::new();
        folder.write("shipped/templates/vertical-tabs/layout.json", "{}");
        let work = r#"{ "name": "Work", "description": "For work." }"#;
        folder.write("setup/configs/work/config.json", work);
        // This can't be chosen.
        folder.write("setup/configs/.hidden/layout.json", "");
        let finder = finder_in(&folder);
        let listed = || -> Vec<_> {
            let configs = finder.list_configs().into_iter();
            configs
                .map(|it| [it.name, it.title, it.description].join("|"))
                .collect()
        };
        assert_eq!(listed(), ["test|test|", "work|Work|For work."]);

        // Live reload sees another name, and another config.
        let look = || finder.look_at_files([]);
        let before = look();
        folder.write("setup/configs/work/config.json", r#"{ "name": "Job" }"#);
        let renamed = look();
        assert_ne!(renamed, before);
        assert_eq!(listed(), ["test|test|", "work|Job|"]);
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
        folder.write("setup/configs/other/layout.json", "{}");
        finder.name_config_in_settings("other").unwrap();
        let settings: serde_json::Value = serde_json::from_str(&folder.read(file)).unwrap();
        let expected = serde_json::json!({
            "config": "other",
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
                "there is no configs/nowhere. There are: one",
            ),
            (
                r#"{ "config": "../one" }"#,
                "must be the name of a folder in configs/",
            ),
            (
                r#"{ "config": 1 }"#,
                "\"config\" must be the name of a folder in configs/",
            ),
            ("{", "settings.json: EOF while parsing"),
            ("{}", "names no \"config\""),
        ] {
            let (name, problems, _) = named(settings);
            assert_eq!(name, "horizontal-tabs");
            assert!(problems.contains(expected), "{problems}");
        }
        let (name, problems, warnings) = named(r#"{ "config": "one", "theme": {}, "colour": 1 }"#);
        assert_eq!(name, "one");
        assert_eq!(problems, "");
        let theme = "\"theme\" is ignored here. It is in the config's config.json now";
        assert!(warnings.contains(theme), "{warnings}");
        assert!(
            warnings.contains("there is no setting \"colour\""),
            "{warnings}"
        );
    }

    #[test]
    fn a_template_can_stay_out_of_the_new_config_menu_and_still_be_in_reference() {
        let folder = TemporaryFolder::new();
        folder.write(
            "shipped/templates/vertical-tabs/config.json",
            r#"{ "name": "Listed" }"#,
        );
        folder.write(
            "shipped/templates/windows-98/config.json",
            r#"{ "name": "Not listed", "inNewConfigFromTemplateMenu": false }"#,
        );
        let finder = finder_in(&folder);
        let listed: Vec<String> = finder
            .list_templates()
            .into_iter()
            .map(|t| t.name)
            .collect();
        assert!(listed.contains(&"vertical-tabs".to_string()), "{listed:?}");
        assert!(!listed.contains(&"windows-98".to_string()), "{listed:?}");
        finder.write_reference_folder(&[], &[]).unwrap();
        let copy = folder
            .path()
            .join("setup/reference/templates/windows-98/config.json");
        assert!(copy.exists());
    }

    #[test]
    fn files_that_never_run_are_named() {
        let folder = TemporaryFolder::new();
        folder.write("shipped/templates/vertical-tabs/layout.json", "template");
        let finder = finder_in(&folder);
        finder.write_reference_folder(&[], &[]).unwrap();
        assert_eq!(finder.find_files_that_never_run(), [""; 0]);
        folder.write("setup/mods/tabs/mod.json", GOOD);
        folder.write(
            "setup/reference/templates/vertical-tabs/layout.json",
            "edited",
        );
        let found = finder.find_files_that_never_run().join("\n");
        for expected in [
            "setup/mods: the browser no longer reads this",
            "Move it into configs/test/mods",
            "vertical-tabs/layout.json: an edit in reference/ never runs",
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
    fn the_scratchpad_keeps_your_files_and_gets_new_instructions_at_every_start() {
        let folder = TemporaryFolder::new();
        let finder = finder_in(&folder);
        let data_folder = folder.path().join("data");
        let scratchpad = finder.write_scratchpad_folder(&data_folder).unwrap();
        assert_eq!(scratchpad, data_folder.join("scratchpad"));
        let instructions = folder.read("data/scratchpad/AGENTS.md");
        assert!(instructions.contains("claude mcp add describe -- describe-browser mcp"));
        assert_eq!(folder.read("data/scratchpad/CLAUDE.md"), "@AGENTS.md\n");
        let setup_folder = folder.path().join("setup");
        assert!(instructions.contains(&format!("`{}`", setup_folder.display())));
        assert!(instructions.contains("`DESCRIBE_SETUP_FOLDER`"));
        assert!(!instructions.contains(PLACE_FOR_THE_SETUP_FOLDER));
        assert!(!setup_folder.join("scratchpad").exists());

        folder.write("data/scratchpad/AGENTS.md", "out of date");
        folder.write("data/scratchpad/notes.md", "mine");
        finder.write_scratchpad_folder(&data_folder).unwrap();
        assert_eq!(folder.read("data/scratchpad/AGENTS.md"), instructions);
        assert_eq!(folder.read("data/scratchpad/notes.md"), "mine");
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
