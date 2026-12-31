//! Writes `reference/` in your setup folder: everything that an agent can look up or copy to
//! change the browser. `check` and editors use parts of it too. The browser itself never
//! reads it.

use super::{START_OF_APP_MODS, is_site_mod_folder, write_file};
use anyhow::{Context as _, Result};
use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

/// What the JSON files in a setup folder can have, for agents and editors. Our own code
/// decides whether a file is right, because it can say more, such as that an action doesn't
/// exist. A test checks that the two agree.
const SCHEMAS: [(&str, &str); 6] = [
    (
        "layout.schema.json",
        include_str!("../../schemas/layout.schema.json"),
    ),
    (
        "shortcuts.schema.json",
        include_str!("../../schemas/shortcuts.schema.json"),
    ),
    (
        "config.schema.json",
        include_str!("../../schemas/config.schema.json"),
    ),
    (
        "settings.schema.json",
        include_str!("../../schemas/settings.schema.json"),
    ),
    (
        "theme.schema.json",
        include_str!("../../schemas/theme.schema.json"),
    ),
    (
        "mod.schema.json",
        include_str!("../../schemas/mod.schema.json"),
    ),
];

const NOTE_IN_LIBRARY: &str = "\
// To use this, import it from `core/component-library`. Don't copy it. A change here does
// nothing. Only if the component should look or work differently, copy this file into your mod's
// folder, change it there, and import that.

";

/// Inside the folder itself, so that Git ignores it whatever your own `.gitignore` says.
const GIT_IGNORE: &str = "# Describe writes this folder again at every start.\n*\n";

/// How to change websites. Beside the guide, because it is long and few requests need it.
const GUIDE_TO_ADDING_OR_BUILDING_SITE_MODS: &str =
    include_str!("../../.claude/skills/change-site-mod-finding/SKILL.md");

/// So that an agent finds what broke a config that was made with an earlier version. It is in the
/// browser itself, so that it is always about this version.
const CHANGES_IN_EACH_VERSION: &str = include_str!("../../CHANGELOG.md");

/// For an agent that comes here without having read the index in the folder above.
const NOTE_FOR_AGENTS: &str = include_str!("note_in_reference_folder.md");
/// Claude Code reads this file, and not `AGENTS.md`.
const NOTE_FOR_CLAUDE: &str = "@AGENTS.md\n";
/// In `reference/`.
const NAME_OF_THE_TYPES_OF_SITE_MOD_COMMANDS: &str = "site-mod-commands.d.ts";
const TYPES_OF_SITE_MOD_COMMANDS: &str = include_str!("../../types/site-mod-commands.d.ts");

pub(super) struct ReferenceFolder {
    folder: PathBuf,
}

impl ReferenceFolder {
    pub fn in_setup_folder(setup_folder: &Path) -> Self {
        Self {
            folder: setup_folder.join("reference"),
        }
    }

    /// The types of everything that mods can import. The list of what installed mods can do
    /// goes there too.
    pub fn api(&self) -> PathBuf {
        self.folder.join("api")
    }

    /// Replaces everything from the last start. Each file has a name and its text. Each of
    /// `templates` is copied from the app's `templates/`.
    pub fn write(
        &self,
        types: &[(String, String)],
        component_library: &[(&str, &str)],
        shipped_folder: &Path,
        templates: &[&str],
    ) -> Result<()> {
        fs::create_dir_all(&self.folder)
            .with_context(|| format!("could not create {}", self.folder.display()))?;
        write_file(&self.folder.join(".gitignore"), GIT_IGNORE)?;
        write_file(&self.folder.join("AGENTS.md"), NOTE_FOR_AGENTS)?;
        write_file(&self.folder.join("CLAUDE.md"), NOTE_FOR_CLAUDE)?;
        write_file(
            &self.folder.join("adding-or-building-site-mods.md"),
            GUIDE_TO_ADDING_OR_BUILDING_SITE_MODS,
        )?;

        write_file(&self.folder.join("CHANGELOG.md"), CHANGES_IN_EACH_VERSION)?;

        let api = self.make_empty_folder("api")?;
        for (name, text) in types {
            write_file(&api.join(name), text)?;
        }
        // Not in `api/`, which editors check view and data mods with: it is for the background
        // code of site mods, which WebKit runs.
        write_file(
            &self.folder.join(NAME_OF_THE_TYPES_OF_SITE_MOD_COMMANDS),
            TYPES_OF_SITE_MOD_COMMANDS,
        )?;
        let library = self.make_empty_folder("component-library")?;
        for (name, code) in component_library {
            write_file(&library.join(name), &format!("{NOTE_IN_LIBRARY}{code}"))?;
        }
        let schemas = self.make_empty_folder("schemas")?;
        for (name, schema) in SCHEMAS {
            write_file(&schemas.join(name), schema)?;
        }
        let defaults = self.make_empty_folder("defaults")?;
        copy_if_there(
            &shipped_folder.join("shortcuts.json"),
            &defaults.join("shortcuts.json"),
        )?;
        copy_if_there(&shipped_folder.join("themes"), &defaults.join("themes"))?;
        let app_mods = self.make_empty_folder("app-mods")?;
        let links = self.make_empty_folder("app-mod-links")?;
        for mod_folder in list_folder(&shipped_folder.join("mods"))? {
            let name = mod_folder.file_name().unwrap_or_default();
            let is_site_mod = is_site_mod_folder(&mod_folder);
            // Those are large, and nobody should change the ad blocker.
            if !is_site_mod {
                let copy = app_mods.join(name);
                copy_if_there(&mod_folder, &copy)?;
                put_schema_of_a_mod_in_a_config(&copy.join("mod.json"))?;
            }
            write_link(&links.join(name), &name.to_string_lossy(), is_site_mod)?;
        }
        // Their `$schema` paths are those of `configs/<name>/`, so that a copy works as it is.
        let copies = self.make_empty_folder("templates")?;
        for name in templates {
            copy_if_there(
                &shipped_folder.join("templates").join(name),
                &copies.join(name),
            )?;
        }
        let example_mods = self.make_empty_folder("example-mods")?;
        for example in list_folder(&shipped_folder.join("example-mods"))? {
            let name = example.file_name().unwrap_or_default();
            copy_if_there(&example, &example_mods.join(name))?;
        }
        // From earlier versions, so that no agent reads old ones.
        for old in ["configs", "built-in-mods"] {
            fs::remove_dir_all(self.folder.join(old)).ok();
        }
        Ok(())
    }

    /// A file in `reference/templates/` that isn't the same as in `original`, because someone
    /// edited it, or `None`. Such edits never run.
    pub fn find_edit_of_template(&self, original: &Path, name: &str) -> Option<PathBuf> {
        find_difference(original, &self.folder.join("templates").join(name))
    }

    /// Another version of the browser may have had other files in it.
    fn make_empty_folder(&self, name: &str) -> Result<PathBuf> {
        let folder = self.folder.join(name);
        match fs::remove_dir_all(&folder) {
            Err(error) if error.kind() != ErrorKind::NotFound => {
                return Err(error)
                    .with_context(|| format!("could not replace {}", folder.display()));
            }
            _ => {}
        }
        fs::create_dir(&folder)
            .with_context(|| format!("could not create {}", folder.display()))?;
        Ok(folder)
    }
}

/// Writes a folder that a config can have in its `mods/` to run this mod of the app.
fn write_link(folder: &Path, name: &str, is_site_mod: bool) -> Result<()> {
    fs::create_dir(folder).with_context(|| format!("could not create {}", folder.display()))?;
    let description = format!(
        "{{\n  \"$schema\": \"../../../../reference/schemas/mod.schema.json\",\n  \
         \"use\": \"{START_OF_APP_MODS}{name}\"\n}}\n"
    );
    let note = match is_site_mod {
        false => format!(
            "This runs `{name}` from the app, so there is no code here. To change it, overwrite \
             this folder with its code:\n`rm -rf configs/<config>/mods/{name} && cp -R \
             reference/app-mods/{name} configs/<config>/mods/{name}`\n"
        ),
        true => format!(
            "This runs `{name}` from the app, so there is no code here. It can't be changed.\n"
        ),
    };
    write_file(&folder.join("mod.json"), &description)?;
    write_file(&folder.join("AGENTS.md"), &note)?;
    write_file(&folder.join("CLAUDE.md"), &note)
}

/// The app mods are at `mods/<name>/` in the app, and their copies should work in
/// `configs/<config>/mods/<name>/`.
fn put_schema_of_a_mod_in_a_config(description: &Path) -> Result<()> {
    let Ok(text) = fs::read_to_string(description) else {
        return Ok(());
    };
    let in_a_config = text.replace(
        "\"../../reference/schemas/mod.schema.json\"",
        "\"../../../../reference/schemas/mod.schema.json\"",
    );
    if in_a_config != text {
        write_file(description, &in_a_config)?;
    }
    Ok(())
}

/// The first file in `copy` that is changed, or added, or else one that is missing from it.
fn find_difference(original: &Path, copy: &Path) -> Option<PathBuf> {
    let relative = |root: &Path| -> Vec<PathBuf> {
        let mut found = Vec::new();
        let mut folders = vec![root.to_path_buf()];
        while let Some(folder) = folders.pop() {
            for path in list_folder(&folder).unwrap_or_default() {
                if path.is_dir() {
                    folders.push(path);
                } else if let Ok(inside) = path.strip_prefix(root) {
                    found.push(inside.to_path_buf());
                }
            }
        }
        found.sort();
        found
    };
    let in_copy = relative(copy);
    let in_original = relative(original);
    for file in &in_copy {
        if fs::read(original.join(file)).ok() != fs::read(copy.join(file)).ok() {
            return Some(copy.join(file));
        }
    }
    let missing = in_original.into_iter().find(|file| !in_copy.contains(file));
    missing.map(|file| copy.join(file))
}

/// Removes what the browser wrote in `types/` before there was a `reference/`, so that no
/// agent reads old types. Anything else in there stays.
pub(super) fn remove_old_types(setup_folder: &Path) {
    let types = setup_folder.join("types");
    for name in ["core.d.ts", "data-mods.d.ts", "actions.d.ts"] {
        fs::remove_file(types.join(name)).ok();
    }
    fs::remove_dir_all(types.join("component-library")).ok();
    // Fails if something is left.
    fs::remove_dir(types).ok();
}

/// Empty if there is no such folder. Leaves out hidden files.
fn list_folder(folder: &Path) -> Result<Vec<PathBuf>> {
    let entries = match fs::read_dir(folder) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        entries => entries.with_context(|| format!("could not read {}", folder.display()))?,
    };
    let paths = entries.flatten().map(|entry| entry.path());
    let is_hidden = |path: &PathBuf| {
        let name = path.file_name().unwrap_or_default();
        name.as_encoded_bytes().starts_with(b".")
    };
    Ok(paths.filter(|path| !is_hidden(path)).collect())
}

/// A file, or a folder with everything in it. That a shipped file is missing is reported
/// by whoever needs it.
pub(super) fn copy_if_there(from: &Path, to: &Path) -> Result<()> {
    if from.is_dir() {
        fs::create_dir(to).with_context(|| format!("could not create {}", to.display()))?;
        for path in list_folder(from)? {
            copy_if_there(&path, &to.join(path.file_name().unwrap_or_default()))?;
        }
    } else if from.is_file() {
        let contents =
            fs::read(from).with_context(|| format!("could not read {}", from.display()))?;
        // Written again, so that a file which can't be changed in the app can be here.
        fs::write(to, contents).with_context(|| format!("could not write {}", to.display()))?;
    }
    Ok(())
}
