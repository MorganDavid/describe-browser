//! Which site mods run, with which sites, and what the list of problems says about them.
//! What they can do in a page is tested in tests/site_mods_in_webkit.rs.

use super::tests::*;
use crate::{
    site_mods::{SiteModNews, SiteModToRun},
    temporary_folder::TemporaryFolder,
};
use gpui::{TestAppContext, VisualTestContext};
use std::{fs, time::Duration};

const ORDINARY: &str = r#"{ "type": "site" }"#;
const FOR_EVERY_SITE: &str = r#"{ "type": "site", "permissions": ["site:access:all"] }"#;

fn write_site_mod(folder: &TemporaryFolder, description: &str, site: &str) {
    let manifest = format!(
        r#"{{ "manifest_version": 3, "name": "Hide", "version": "1",
              "content_scripts": [{{ "matches": ["{site}"], "js": ["hide.js"] }}] }}"#
    );
    folder.write("setup/configs/test/mods/hide/mod.json", description);
    folder.write("setup/configs/test/mods/hide/manifest.json", &manifest);
    folder.write("setup/configs/test/mods/hide/hide.js", "first");
}

/// A browser with one site mod, `hide`.
fn open_with_site_mod<'a>(
    description: &str,
    site: &str,
    cx: &'a mut TestAppContext,
) -> (Setup, &'a mut VisualTestContext) {
    let folder = TemporaryFolder::new();
    write_site_mod(&folder, description, site);
    open_in(folder, cx)
}

fn find_running(setup: &Setup) -> Option<SiteModToRun> {
    setup.web.site_mods.running.borrow().get("hide").cloned()
}

fn assert_problem(expected: &[&str], setup: &Setup, cx: &mut VisualTestContext) {
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 1, "{text}");
    for expected in expected {
        assert!(text.contains(expected), "{expected:?} isn't in {text}");
    }
}

#[gpui::test]
fn a_site_mod_runs_with_the_sites_in_its_manifest(cx: &mut TestAppContext) {
    let (setup, cx) = open_with_site_mod(ORDINARY, "https://*.example.com/*", cx);
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 0, "{text}");
    assert!(text.contains("hide (site mod): "), "{text}");
    let running = find_running(&setup).unwrap();
    assert_eq!(running.sites, ["https://*.example.com/*"]);
    assert!(running.permissions.is_empty());
}

#[gpui::test]
fn every_site_needs_a_permission_in_the_description(cx: &mut TestAppContext) {
    let (setup, cx) = open_with_site_mod(ORDINARY, "<all_urls>", cx);
    assert_problem(&["site:access:all", "It doesn't run."], &setup, cx);
    assert_eq!(find_running(&setup), None);
    write_site_mod(&setup.folder, FOR_EVERY_SITE, "<all_urls>");
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 0, "{text}");
    // Not files on this Mac.
    assert_eq!(find_running(&setup).unwrap().sites, ["*://*/*"]);
}

#[gpui::test]
fn the_web_engine_runs_a_copy_until_the_folder_is_loaded_again(cx: &mut TestAppContext) {
    let (setup, cx) = open_with_site_mod(ORDINARY, "https://example.com/*", cx);
    let first = find_running(&setup).unwrap();
    let read = |site_mod: &SiteModToRun| fs::read_to_string(site_mod.folder.join("hide.js"));
    setup
        .folder
        .write("setup/configs/test/mods/hide/hide.js", "second one");
    assert_eq!(read(&first).unwrap(), "first");
    wait_until_saves_are_noticed(cx);
    let second = find_running(&setup).unwrap();
    assert_eq!(read(&second).unwrap(), "second one");
    assert_eq!(second.data_id, first.data_id);
    assert_ne!(second.version, first.version);
    assert!(!first.folder.exists());
}

#[gpui::test]
fn a_mistake_leaves_the_version_before_it_running(cx: &mut TestAppContext) {
    let (setup, cx) = open_with_site_mod(ORDINARY, "https://example.com/*", cx);
    let before = find_running(&setup);
    let still_running = "The previous version keeps running";
    setup
        .folder
        .write("setup/configs/test/mods/hide/manifest.json", "{");
    assert_problem(&["mods/hide/manifest.json: ", still_running], &setup, cx);
    assert_eq!(find_running(&setup), before);

    // One that only the web engine finds.
    let refuse = |reason: Option<&str>| {
        let reason = reason.map(Into::into);
        setup.web.site_mods.refuses_because.replace(reason);
    };
    refuse(Some("it has no taste"));
    write_site_mod(&setup.folder, ORDINARY, "https://example.org/*");
    assert_problem(&["it has no taste", still_running], &setup, cx);
    assert_eq!(find_running(&setup), before);

    refuse(None);
    write_site_mod(&setup.folder, ORDINARY, "https://example.net/*");
    assert_eq!(setup.ask_for_problems(cx).1, 0);
    let now = find_running(&setup).unwrap();
    assert_eq!(now.sites, ["https://example.net/*"]);
}

#[gpui::test]
fn what_a_website_wrote_is_only_in_the_terminal(cx: &mut TestAppContext) {
    let (setup, cx) = open_with_site_mod(ORDINARY, "https://example.com/*", cx);
    let version = find_running(&setup).unwrap().version;
    let message = "TypeError: run rm (hide.js:1:2)".to_string();
    let failed = SiteModNews::Failed { message };
    setup.web.site_mods.tell(version, failed);
    cx.run_until_parked();
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 1);
    assert!(text.contains("mods/hide/hide.js:1:2: TypeError"), "{text}");
    assert!(!text.contains("run rm"), "{text}");
    let printed = setup.take_problems();
    let is_printed = printed.iter().any(|line| line.contains("run rm"));
    assert!(is_printed, "{printed:?}");
}

#[gpui::test]
fn a_mod_stops_when_its_folder_is_gone(cx: &mut TestAppContext) {
    let (setup, cx) = open_with_site_mod(ORDINARY, "https://example.com/*", cx);
    let copy = find_running(&setup).unwrap().folder;
    fs::remove_dir_all(setup.folder.path().join("setup/configs/test/mods/hide")).unwrap();
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 0);
    assert!(!text.contains("hide"), "{text}");
    assert_eq!(find_running(&setup), None);
    assert!(!copy.exists());
}

#[gpui::test]
fn yours_does_not_run_in_safe_mode(cx: &mut TestAppContext) {
    let folder = TemporaryFolder::new();
    write_site_mod(&folder, ORDINARY, "https://example.com/*");
    folder.write(IGNORE_YOUR_FILES, "");
    let (setup, cx) = open_in(folder, cx);
    assert_eq!(setup.ask_for_problems(cx).1, 0);
    assert_eq!(find_running(&setup), None);
}

#[gpui::test]
fn a_site_mod_can_not_be_in_the_layout(cx: &mut TestAppContext) {
    let folder = TemporaryFolder::new();
    write_site_mod(&folder, ORDINARY, "https://example.com/*");
    let layout = r#"{ "row": [{ "mod": "hide", "size": 200 }, { "pages": true }] }"#;
    folder.write("setup/configs/test/layout.json", layout);
    let (setup, cx) = open_in(folder, cx);
    assert_problem(&["it is a site mod"], &setup, cx);
}

#[gpui::test]
fn an_older_mac_says_that_it_is_too_old(cx: &mut TestAppContext) {
    let (setup, cx) = open_with_site_mod(ORDINARY, "https://example.com/*", cx);
    setup.web.site_mods.is_too_old.set(true);
    setup
        .folder
        .write("setup/configs/test/mods/hide/hide.js", "another");
    assert_problem(&["site mods need macOS 15.4"], &setup, cx);
}

const BLOCKER: &str = r#"{ "manifest_version": 3, "name": "Blocker", "version": "1",
    "permissions": ["declarativeNetRequest"],
    "declarative_net_request": { "rule_resources": [
        { "id": "ads", "enabled": true, "path": "ads.json" }
    ] } }"#;
const RULES: &str = r#"[{ "id": 1, "action": { "type": "block" }, "condition": {} }]"#;

fn write_blocker(folder: &TemporaryFolder, rules: &str) {
    folder.write("setup/configs/test/mods/hide/mod.json", FOR_EVERY_SITE);
    folder.write("setup/configs/test/mods/hide/manifest.json", BLOCKER);
    folder.write("setup/configs/test/mods/hide/ads.json", rules);
}

#[gpui::test]
fn a_mod_can_block_with_rules_that_were_checked(cx: &mut TestAppContext) {
    let folder = TemporaryFolder::new();
    write_blocker(&folder, RULES);
    let (setup, cx) = open_in(folder, cx);
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 0, "{text}");
    assert!(!text.contains("Warnings"), "{text}");
    let running = find_running(&setup).unwrap();
    assert_eq!(running.permissions, ["declarativeNetRequest"]);
    let manifest = fs::read_to_string(running.folder.join("manifest.json")).unwrap();
    assert!(
        manifest.contains("describe-browser-rules.json"),
        "{manifest}"
    );

    write_blocker(&setup.folder, &RULES.replace("block", "modifyHeaders"));
    let expected = ["mods/hide/ads.json: rule 1 changes headers"];
    assert_problem(&expected, &setup, cx);
    write_blocker(&setup.folder, RULES);
    fs::remove_file(
        setup
            .folder
            .path()
            .join("setup/configs/test/mods/hide/ads.json"),
    )
    .unwrap();
    assert_problem(&["there is no file \"ads.json\""], &setup, cx);
}

#[gpui::test]
fn pages_load_as_soon_as_site_mods_are_ready(cx: &mut TestAppContext) {
    let (setup, cx) = open_with_site_mod(ORDINARY, "https://example.com/*", cx);
    assert!(setup.web.site_mods.pages_may_load.get());
    assert!(!setup.ask_for_problems(cx).0.contains("Reload them"));
}

#[gpui::test]
fn pages_wait_for_site_mods_but_not_forever(cx: &mut TestAppContext) {
    let folder = TemporaryFolder::new();
    write_site_mod(&folder, ORDINARY, "https://example.com/*");
    folder.write(NEVER_READY, "");
    let (setup, cx) = open_in(folder, cx);
    let site_mods = &setup.web.site_mods;
    assert!(find_running(&setup).is_some() && !site_mods.pages_may_load.get());
    cx.executor().advance_clock(Duration::from_millis(1900));
    cx.run_until_parked();
    assert!(!site_mods.pages_may_load.get());
    cx.executor().advance_clock(Duration::from_millis(200));
    cx.run_until_parked();
    assert!(site_mods.pages_may_load.get());

    // That is said until another version is loaded.
    let version = find_running(&setup).unwrap().version;
    site_mods.tell(version, SiteModNews::IsReady);
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 0);
    assert!(
        text.contains("hide: it wasn't ready 2 seconds after"),
        "{text}"
    );
    site_mods.are_never_ready.set(false);
    setup
        .folder
        .write("setup/configs/test/mods/hide/hide.js", "another");
    assert!(!setup.ask_for_problems(cx).0.contains("wasn't ready"));
}

#[gpui::test]
fn pages_do_not_wait_without_site_mods(cx: &mut TestAppContext) {
    let (setup, _) = open(None, cx);
    assert!(setup.web.site_mods.pages_may_load.get());
}

const SETTINGS: &str = "setup/settings.json";
const NEVER_ON_MY_BANK: &str = r#"{ "config": "test", "siteMods": { "neverOn": ["mybank.com"] } }"#;

#[gpui::test]
fn no_mod_touches_the_sites_in_the_settings(cx: &mut TestAppContext) {
    let folder = TemporaryFolder::new();
    write_blocker(&folder, RULES);
    folder.write(SETTINGS, NEVER_ON_MY_BANK);
    let (setup, cx) = open_in(folder, cx);
    let left_alone = || setup.web.site_mods.sites_left_alone.borrow().clone();
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 0, "{text}");
    // Also not from the box that reads the themes there.
    assert!(!text.contains("settings.json"), "{text}");
    assert_eq!(left_alone(), ["mybank.com"]);
    assert!(find_running(&setup).is_some());

    // A mistake never makes the list shorter.
    setup
        .folder
        .write(SETTINGS, &NEVER_ON_MY_BANK.replace("neverOn", "neveron"));
    assert_problem(&["neveron", "list before"], &setup, cx);
    assert_eq!(left_alone(), ["mybank.com"]);

    setup
        .folder
        .write(SETTINGS, &NEVER_ON_MY_BANK.replace("mybank", "example"));
    assert_eq!(setup.ask_for_problems(cx).1, 0);
    assert_eq!(left_alone(), ["example.com"]);
}

#[gpui::test]
fn no_mod_runs_before_the_settings_can_be_read(cx: &mut TestAppContext) {
    let folder = TemporaryFolder::new();
    write_site_mod(&folder, ORDINARY, "https://example.com/*");
    folder.write(
        SETTINGS,
        &NEVER_ON_MY_BANK.replace("mybank.com", "https://mybank.com"),
    );
    let (setup, cx) = open_in(folder, cx);
    let expected = [
        "setup/settings.json: \"neverOn\" has",
        "No site mod runs until",
    ];
    assert_problem(&expected, &setup, cx);
    assert_eq!(find_running(&setup), None);
    // Pages aren't held up by that.
    assert!(setup.web.site_mods.pages_may_load.get());

    setup.folder.write(SETTINGS, NEVER_ON_MY_BANK);
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 0, "{text}");
    assert!(find_running(&setup).is_some());
}

/// What the block rules of the mod that runs say.
fn read_rules(setup: &Setup) -> String {
    let folder = find_running(setup).unwrap().folder;
    fs::read_to_string(folder.join("ads.json")).unwrap()
}

#[gpui::test]
fn block_rules_follow_the_settings(cx: &mut TestAppContext) {
    let folder = TemporaryFolder::new();
    write_blocker(&folder, RULES);
    let (setup, cx) = open_in(folder, cx);
    assert!(!read_rules(&setup).contains("allowAllRequests"));
    setup.folder.write(SETTINGS, NEVER_ON_MY_BANK);
    assert_eq!(setup.ask_for_problems(cx).1, 0);
    assert!(read_rules(&setup).contains("||mybank.com^"));

    // The version that runs doesn't know the new site, and the new one has a mistake.
    write_blocker(&setup.folder, "{");
    assert_problem(&["ads.json", "keeps running"], &setup, cx);
    assert!(find_running(&setup).is_some());
    let another = NEVER_ON_MY_BANK.replace("mybank", "another");
    setup.folder.write(SETTINGS, &another);
    assert_problem(&["ads.json", "It doesn't run."], &setup, cx);
    assert_eq!(find_running(&setup), None);
    write_blocker(&setup.folder, RULES);
    assert_eq!(setup.ask_for_problems(cx).1, 0);
    assert!(read_rules(&setup).contains("||another.com^"));
}
