//! Which site mods run, with which sites, and what the list of problems says about them.
//! What they can do in a page is tested in tests/site_mods_in_webkit.rs.

use super::tests::*;
use crate::{
    site_mods::{SiteModNews, SiteModToRun},
    temporary_folder::TemporaryFolder,
};
use gpui::{TestAppContext, VisualTestContext};
use std::fs;

const ORDINARY: &str = r#"{ "type": "site" }"#;
const FOR_EVERY_SITE: &str = r#"{ "type": "site", "permissions": ["site:access:all"] }"#;

fn write_site_mod(folder: &TemporaryFolder, description: &str, site: &str) {
    let manifest = format!(
        r#"{{ "manifest_version": 3, "name": "Hide", "version": "1",
              "content_scripts": [{{ "matches": ["{site}"], "js": ["hide.js"] }}] }}"#
    );
    folder.write("setup/mods/hide/mod.json", description);
    folder.write("setup/mods/hide/manifest.json", &manifest);
    folder.write("setup/mods/hide/hide.js", "first");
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
    setup.folder.write("setup/mods/hide/hide.js", "second one");
    assert_eq!(read(&first).unwrap(), "first");
    wait_a_second(cx);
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
    let still_running = "previous version is still running";
    setup.folder.write("setup/mods/hide/manifest.json", "{");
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
    fs::remove_dir_all(setup.folder.path().join("setup/mods/hide")).unwrap();
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 0);
    assert!(!text.contains("hide"), "{text}");
    assert_eq!(find_running(&setup), None);
    assert!(!copy.exists());
}

#[gpui::test]
fn it_does_not_run_without_your_mods(cx: &mut TestAppContext) {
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
    folder.write("setup/layout.json", layout);
    let (setup, cx) = open_in(folder, cx);
    assert_problem(&["it is a site mod"], &setup, cx);
}

#[gpui::test]
fn an_older_mac_says_that_it_is_too_old(cx: &mut TestAppContext) {
    let (setup, cx) = open_with_site_mod(ORDINARY, "https://example.com/*", cx);
    setup.web.site_mods.is_too_old.set(true);
    setup.folder.write("setup/mods/hide/hide.js", "another");
    assert_problem(&["site mods need macOS 15.4"], &setup, cx);
}
