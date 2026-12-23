//! Copies a template from the app into `configs/`. From then on it is the user's, and the
//! browser never changes it.

use super::{reference_folder::copy_if_there, write_file};
use anyhow::{Context as _, Result, ensure};
use std::{fs, path::Path};

/// The name of the first config in `configs/`. Later ones are `my-config-2` and so on.
const NAME: &str = "my-config";
const TITLE: &str = "My config";
/// In `configs/`, until all of it is there.
const UNFINISHED: &str = ".new-config-unfinished";

/// Returns the name of the new folder.
pub(super) fn copy_template_into_configs(configs: &Path, template: &Path) -> Result<String> {
    ensure!(template.is_dir(), "the app has no {}", template.display());
    fs::create_dir_all(configs)
        .with_context(|| format!("could not create {}", configs.display()))?;
    let unfinished = configs.join(UNFINISHED);
    if fs::symlink_metadata(&unfinished).is_ok() {
        fs::remove_dir_all(&unfinished)
            .with_context(|| format!("could not remove {}", unfinished.display()))?;
    }
    copy_if_there(template, &unfinished)?;
    let (name, title) = find_free_name(configs);
    give_title(&unfinished.join("config.json"), &title)?;
    let config = configs.join(&name);
    fs::rename(&unfinished, &config)
        .with_context(|| format!("could not create {}", config.display()))?;
    Ok(name)
}

/// Of the folder, and for people.
fn find_free_name(configs: &Path) -> (String, String) {
    let later = (2..).map(|number| (format!("{NAME}-{number}"), format!("{TITLE} {number}")));
    let mut all = std::iter::once((NAME.to_string(), TITLE.to_string())).chain(later);
    let is_free = |(name, _): &(String, String)| fs::symlink_metadata(configs.join(name)).is_err();
    all.find(is_free).unwrap_or_default()
}

fn give_title(description: &Path, title: &str) -> Result<()> {
    let text = fs::read_to_string(description)
        .with_context(|| format!("could not read {}", description.display()))?;
    let mut config: serde_json::Value = serde_json::from_str(&text)
        .with_context(|| format!("could not understand {}", description.display()))?;
    config["name"] = title.into();
    write_file(description, &format!("{config:#}\n"))
}

#[cfg(test)]
mod tests {
    use super::super::ModFinder;
    use crate::temporary_folder::TemporaryFolder;

    fn start(folder: &TemporaryFolder) -> ModFinder {
        ModFinder::new(folder.path().join("setup"), folder.path().join("shipped"))
    }

    fn ship(folder: &TemporaryFolder, layout: &str) {
        let template = "shipped/templates/vertical-tabs";
        folder.write(&format!("{template}/layout.json"), layout);
        let config = r#"{ "name": "Vertical tabs", "description": "Tabs." }"#;
        folder.write(&format!("{template}/config.json"), config);
        folder.write(&format!("{template}/mods/tabs/main.js"), "tabs");
    }

    #[test]
    fn each_new_config_is_a_copy_that_is_chosen_and_never_changes() {
        let folder = TemporaryFolder::new();
        ship(&folder, "one");
        // From a copy that was cut short.
        folder.write("setup/configs/.new-config-unfinished/layout.json", "half");
        assert!(start(&folder).has_no_config_yet());
        for (name, title) in [("my-config", "My config"), ("my-config-2", "My config 2")] {
            let finder = start(&folder);
            finder.create_config_from_template("vertical-tabs").unwrap();
            assert!(!finder.has_no_config_yet());
            let config = start(&folder).choose_config_from_settings().clone();
            assert_eq!((&*config.name, &*config.title), (name, title));
            assert!(config.problems.is_empty() && !config.runs_from_the_app);
            let read = |file: &str| folder.read(&format!("setup/configs/{name}/{file}"));
            assert_eq!(read("layout.json"), "one");
            assert_eq!(read("mods/tabs/main.js"), "tabs");
            assert!(read("config.json").contains("Tabs."));
        }
        // A newer browser has another template.
        ship(&folder, "two");
        start(&folder).choose_config_from_settings();
        assert_eq!(folder.read("setup/configs/my-config/layout.json"), "one");
    }

    #[test]
    fn nothing_is_copied_if_it_can_not_be_chosen() {
        let folder = TemporaryFolder::new();
        ship(&folder, "one");
        folder.write("setup/settings.json", "{");
        let finder = start(&folder);
        let error = finder.create_config_from_template("vertical-tabs");
        assert!(error.unwrap_err().to_string().contains("settings.json"));
        assert!(!folder.path().join("setup/configs").exists());
        assert_eq!(folder.read("setup/settings.json"), "{");
        assert!(finder.create_config_from_template("../mods").is_err());
    }

    #[test]
    fn someone_with_settings_or_a_config_is_not_new() {
        for file in ["setup/settings.json", "setup/configs/other/layout.json"] {
            let folder = TemporaryFolder::new();
            folder.write(file, "{}");
            assert!(!start(&folder).has_no_config_yet());
        }
    }
}
