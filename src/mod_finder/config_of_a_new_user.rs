//! Gives someone who opens the browser for the first time a config of their own, so that
//! their first change needs no restart. It is a copy of a default. Until they change it, it
//! follows that default, or they would miss what later versions of the browser improve.

use super::{DEFAULT_CONFIG, DEFAULT_CONFIGS, reference_folder::copy_if_there, write_file};
use anyhow::{Context as _, Result, ensure};
use std::{
    fs,
    path::{Path, PathBuf},
};
use uuid::Uuid;

/// The name of its folder in `configs/`.
pub(super) const CONFIG_OF_A_NEW_USER: &str = "my-config";
const TITLE: &str = "My config";
const SETTINGS: &str = r#"{
  "$schema": "./reference/schemas/settings.schema.json",
  "config": "my-config"
}
"#;
/// In `configs/`, beside the config and not in it, so that it isn't shared with it. Says
/// which default the config is a copy of, and what its files were like when we wrote them.
const AS_WE_WROTE_IT: &str = ".my-config-as-written";
/// In `configs/` too, until all of it is there.
const UNFINISHED: &str = ".my-config-unfinished";

/// Copies a default to `configs/my-config/`, unless that is there, and chooses it in
/// `settings.json`.
///
/// In future, there will be a selector before the browser opens, where a new user picks
/// default-modern or default-traditional. What they pick is then copied here, instead of
/// always `DEFAULT_CONFIG`.
pub(super) fn give_config_to_new_user(setup_folder: &Path, shipped_folder: &Path) -> Result<()> {
    let configs = setup_folder.join("configs");
    if fs::symlink_metadata(configs.join(CONFIG_OF_A_NEW_USER)).is_err() {
        copy_default_config(&configs, shipped_folder, DEFAULT_CONFIG)?;
    }
    // Last, so that it never names a config that isn't there.
    write_file(&setup_folder.join("settings.json"), SETTINGS)
}

/// Copies the default again if this browser has another version of it, and nobody changed
/// the copy since we wrote it.
pub(super) fn update_config_if_unchanged(setup_folder: &Path, shipped_folder: &Path) -> Result<()> {
    let configs = setup_folder.join("configs");
    let Ok(written) = fs::read_to_string(configs.join(AS_WE_WROTE_IT)) else {
        return Ok(());
    };
    let Some((default, fingerprint)) = written.trim().split_once(' ') else {
        return Ok(());
    };
    let is_unchanged = take_fingerprint(&configs.join(CONFIG_OF_A_NEW_USER))
        .is_some_and(|now| now.to_string() == fingerprint);
    if !is_unchanged || !DEFAULT_CONFIGS.contains(&default) {
        return Ok(());
    }
    copy_default_config(&configs, shipped_folder, default)
}

fn copy_default_config(configs: &Path, shipped_folder: &Path, default: &str) -> Result<()> {
    let shipped = shipped_folder.join("configs").join(default);
    ensure!(shipped.is_dir(), "the app has no {}", shipped.display());
    let config = configs.join(CONFIG_OF_A_NEW_USER);
    let unfinished = configs.join(UNFINISHED);
    fs::create_dir_all(configs)
        .with_context(|| format!("could not create {}", configs.display()))?;
    remove_folder(&unfinished)?;
    copy_if_there(&shipped, &unfinished)?;
    give_title(&unfinished.join("config.json"))?;
    let fingerprint = take_fingerprint(&unfinished);
    let fingerprint = fingerprint.context("could not read the new copy")?;
    if take_fingerprint(&config) == Some(fingerprint) {
        return remove_folder(&unfinished);
    }
    remove_folder(&config)?;
    fs::rename(&unfinished, &config)
        .with_context(|| format!("could not create {}", config.display()))?;
    write_file(
        &configs.join(AS_WE_WROTE_IT),
        &format!("{default} {fingerprint}\n"),
    )
}

fn give_title(description: &Path) -> Result<()> {
    let text = fs::read_to_string(description)
        .with_context(|| format!("could not read {}", description.display()))?;
    let mut config: serde_json::Value = serde_json::from_str(&text)
        .with_context(|| format!("could not understand {}", description.display()))?;
    config["name"] = TITLE.into();
    write_file(description, &format!("{config:#}\n"))
}

fn remove_folder(folder: &Path) -> Result<()> {
    if fs::symlink_metadata(folder).is_err() {
        return Ok(());
    }
    fs::remove_dir_all(folder).with_context(|| format!("could not remove {}", folder.display()))
}

/// The same for as long as every file in the folder is. `None` if that can't be told, or
/// if there is a link, which only a person makes.
fn take_fingerprint(folder: &Path) -> Option<Uuid> {
    let mut files = Vec::new();
    list_every_file(folder, &mut files)?;
    files.sort();
    let mut bytes = Vec::new();
    for file in files {
        let contents = fs::read(&file).ok()?;
        let name = file.strip_prefix(folder).ok()?.as_os_str();
        for part in [name.as_encoded_bytes(), &contents] {
            bytes.extend(part.len().to_le_bytes());
            bytes.extend(part);
        }
    }
    Some(Uuid::new_v5(&Uuid::NAMESPACE_URL, &bytes))
}

/// Also hidden files, such as those of Git, or we would delete them with the old copy. Only
/// not those that Finder leaves behind.
fn list_every_file(folder: &Path, files: &mut Vec<PathBuf>) -> Option<()> {
    if !fs::symlink_metadata(folder).ok()?.is_dir() {
        return None;
    }
    for entry in fs::read_dir(folder).ok()? {
        let entry = entry.ok()?;
        let kind = entry.file_type().ok()?;
        if kind.is_dir() {
            list_every_file(&entry.path(), files)?;
        } else if !kind.is_file() {
            return None;
        } else if entry.file_name() != ".DS_Store" {
            files.push(entry.path());
        }
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::super::ModFinder;
    use crate::temporary_folder::TemporaryFolder;
    use std::fs;

    const LAYOUT: &str = "setup/configs/my-config/layout.json";

    /// As each start of the browser does.
    fn start(folder: &TemporaryFolder) -> String {
        let finder = ModFinder::new(folder.path().join("setup"), folder.path().join("shipped"));
        finder.prepare_config_of_a_new_user().unwrap();
        finder.choose_config_from_settings().name.clone()
    }

    fn ship(folder: &TemporaryFolder, layout: &str) {
        folder.write("shipped/configs/default-modern/layout.json", layout);
        let config = r#"{ "name": "Default modern", "description": "Tabs." }"#;
        folder.write("shipped/configs/default-modern/config.json", config);
    }

    #[test]
    fn a_new_user_gets_a_copy_of_the_default() {
        let folder = TemporaryFolder::new();
        ship(&folder, "one");
        folder.write("shipped/configs/default-modern/mods/tabs/main.js", "tabs");
        assert_eq!(start(&folder), "my-config");
        assert_eq!(folder.read(LAYOUT), "one");
        let code = folder.read("setup/configs/my-config/mods/tabs/main.js");
        assert_eq!(code, "tabs");
        let config = folder.read("setup/configs/my-config/config.json");
        assert!(config.contains("My config") && config.contains("Tabs."));
    }

    #[test]
    fn the_copy_follows_the_default_until_it_is_changed() {
        let folder = TemporaryFolder::new();
        ship(&folder, "one");
        folder.write("shipped/configs/default-modern/mods/old/main.js", "");
        start(&folder);
        // Finder does this when someone only looks at it.
        folder.write("setup/configs/my-config/.DS_Store", "");
        ship(&folder, "two");
        fs::remove_dir_all(folder.path().join("shipped/configs/default-modern/mods")).unwrap();
        start(&folder);
        assert_eq!(folder.read(LAYOUT), "two");
        let mods = folder.path().join("setup/configs/my-config/mods");
        assert!(!mods.exists());

        folder.write(LAYOUT, "mine");
        ship(&folder, "three");
        start(&folder);
        assert_eq!(folder.read(LAYOUT), "mine");
    }

    #[test]
    fn a_file_that_was_added_is_never_lost() {
        for added in ["mods/mine/main.js", ".git/HEAD"] {
            let folder = TemporaryFolder::new();
            ship(&folder, "one");
            start(&folder);
            let added = format!("setup/configs/my-config/{added}");
            folder.write(&added, "mine");
            ship(&folder, "two");
            start(&folder);
            assert_eq!(folder.read(&added), "mine");
            assert_eq!(folder.read(LAYOUT), "one");
        }
    }

    #[test]
    fn someone_who_chose_a_config_gets_none() {
        for file in ["setup/settings.json", "setup/configs/other/layout.json"] {
            let folder = TemporaryFolder::new();
            ship(&folder, "one");
            folder.write(file, "{}");
            assert_eq!(start(&folder), "default-modern");
            assert!(!folder.path().join("setup/configs/my-config").exists());
        }
    }
}
