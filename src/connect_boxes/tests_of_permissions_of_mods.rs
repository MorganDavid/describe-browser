//! What mods can only do with a line in their `mod.json`: open web pages, read what pages say
//! and fetch. The errors matter most, because an agent fixes an old config with them.

use super::{tests::*, tests_of_floating_panels::*};
use crate::temporary_folder::TemporaryFolder;
use gpui::{TestAppContext, VisualTestContext};
use std::time::Duration;

const DESCRIPTION: &str = "setup/configs/test/mods/vertical-tabs/mod.json";

/// A mod that tries everything when it is clicked, with this in its `mod.json`, and the files
/// of the browser.
fn open_mod_with<'a>(
    lines: &str,
    tries: &[&str],
    cx: &'a mut TestAppContext,
) -> (Setup, &'a mut VisualTestContext) {
    let tries: Vec<_> = tries
        .iter()
        .map(|code| {
            format!(
                "try {{ {code}; console.log('fine'); }} \
                 catch (error) {{ console.log(error.message); }}"
            )
        })
        .collect();
    let on_click = format!("(async () => {{ {} }})();", tries.join("\n"));
    let code = format!(
        "import {{ findInPage, highlightRanges }} from \"core/page\";\n{}",
        test_mod("", &on_click)
    );
    let folder = TemporaryFolder::new();
    write_mod_in(&folder, "vertical-tabs", &code);
    folder.write(DESCRIPTION, &describe(lines));
    open_in(folder, cx)
}

fn describe(lines: &str) -> String {
    format!(r#"{{ "type": "view", "entry": "main.js", "core": "1"{lines} }}"#)
}

fn click_and_take_said(setup: &Setup, cx: &mut VisualTestContext) -> Vec<String> {
    setup.take_problems();
    click_panel(100., cx);
    wait_until_saves_are_noticed(cx);
    let said = setup.take_problems().into_iter();
    said.filter_map(|said| Some(said.strip_prefix("vertical-tabs info: ")?.to_string()))
        .collect()
}

#[gpui::test]
fn opening_pages_and_reading_their_text_need_a_permission(cx: &mut TestAppContext) {
    const TRIES: [&str; 5] = [
        "core.openTab('https://a.example/')",
        "core.navigateTab(core.getShownTab().id, 'https://b.example/')",
        "await findInPage({ tabId: core.getOpenTabs()[0].id, text: 'needle' })",
        // These need nothing.
        "highlightRanges({ tabId: core.getOpenTabs()[0].id, highlightName: 'a', ranges: [] })",
        "core.openTab('mod://how-to-modify-browser')",
    ];
    let (setup, cx) = open_mod_with("", &TRIES, cx);
    let first = setup.web.open_tabs()[0];
    setup.web.set_text(first, "One needle.");
    let missing = |function: &str, permission: &str| {
        let module = match function {
            "findInPage" => "core/page",
            _ => "core/tabs",
        };
        format!(
            r#"`{module}.{function}`: {function}() needs "{permission}" in "permissions" of this mod's mod.json"#
        )
    };
    let open = |function| missing(function, "tabs:open-any-page");
    let find = missing("findInPage", "pages:read-text");
    let fine = || "fine".to_string();
    let expected = [
        open("openTab"),
        open("navigateTab"),
        find.clone(),
        fine(),
        fine(),
    ];
    assert_eq!(click_and_take_said(&setup, cx), expected);
    assert_eq!(setup.web.open_tabs(), [first]);

    // Each permission is only for its own. A change is used as soon as it is saved.
    let one = r#", "permissions": ["tabs:open-any-page"]"#;
    setup.folder.write(DESCRIPTION, &describe(one));
    wait_until_saves_are_noticed(cx);
    let expected = [fine(), fine(), find, fine(), fine()];
    assert_eq!(click_and_take_said(&setup, cx), expected);
    let other = r#", "permissions": ["pages:read-text"]"#;
    setup.folder.write(DESCRIPTION, &describe(other));
    wait_until_saves_are_noticed(cx);
    let expected = [open("openTab"), open("navigateTab"), fine(), fine(), fine()];
    assert_eq!(click_and_take_said(&setup, cx), expected);
}

/// That an answer arrives, and what a redirect may do, needs a website: see
/// `tests/site_mods_in_webkit.rs`.
#[gpui::test]
fn a_mod_fetches_only_from_what_its_file_names(cx: &mut TestAppContext) {
    const TRIES: [&str; 6] = [
        "await fetch('https://localhost:1/other/')",
        "await fetch('https://localhost:1/allowed-not/')",
        "await fetch('https://localhost:2/allowed/')",
        "await fetch('https://a.localhost:1/allowed/')",
        "await fetch('http://localhost:1/allowed/', { method: 'POST' })",
        // Nothing listens there, so it is allowed and fails.
        "await fetch('https://localhost:1/allowed/a?b=c', { method: 'DELETE' })",
    ];
    let list = r#", "websitesThisModMayFetchFrom": ["https://localhost:1/allowed/"]"#;
    let (setup, cx) = open_mod_with(list, &TRIES, cx);
    cx.executor().allow_parking();
    let mut said = click_and_take_said(&setup, cx);
    for _ in 0..100 {
        if said.len() == TRIES.len() {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
        cx.run_until_parked();
        let more = setup.take_problems().into_iter();
        said.extend(more.filter_map(|it| Some(it.strip_prefix("vertical-tabs info: ")?.into())));
    }
    let needs = |address: &str, website: &str| {
        format!(
            r#"fetch() of {address} needs "{website}" in "websitesThisModMayFetchFrom" of this mod's mod.json"#
        )
    };
    let refused = [
        needs("https://localhost:1/other/", "https://localhost:1/"),
        needs("https://localhost:1/allowed-not/", "https://localhost:1/"),
        needs("https://localhost:2/allowed/", "https://localhost:2/"),
        needs("https://a.localhost:1/allowed/", "https://a.localhost:1/"),
        "fetch() of http://localhost:1/allowed/ can't work, because only https addresses can be \
         fetched"
            .into(),
    ];
    assert_eq!(said[..refused.len()], refused);
    let failed = said.last().unwrap();
    assert!(
        !failed.contains("mod.json") && failed.contains("failed"),
        "{failed}"
    );
}

/// A mistake there names the line, and the mod before it goes on.
#[gpui::test]
fn a_mistake_in_the_permissions_is_told(cx: &mut TestAppContext) {
    let (setup, cx) = open_mod_with("", &[], cx);
    for (line, expected) in [
        (r#", "permissions": ["tabs:open"]"#, "tabs:open-any-page"),
        (
            r#", "websitesThisModMayFetchFrom": ["https://*.github.com/"]"#,
            "https://*.github.com/",
        ),
    ] {
        setup.folder.write(DESCRIPTION, &describe(line));
        let (text, exit_code) = setup.ask_for_problems(cx);
        assert_eq!(exit_code, 1);
        assert!(text.contains(expected), "{text}");
    }
}

/// What each template needs is in the `mod.json` of its mods and of the app mods.
#[gpui::test]
fn every_template_opens_pages_and_finds_text(cx: &mut TestAppContext) {
    for template in ["vertical-tabs", "horizontal-tabs", "windows-98"] {
        let mut cx = cx.new_app();
        let folder = TemporaryFolder::new();
        write_config_from_template(&folder, template);
        let (setup, cx) = open_in(folder, &mut cx);
        press_keys("cmd-t", cx);
        cx.simulate_input("typed.example");
        press_keys("enter", cx);
        wait_until_saves_are_noticed(cx);
        let tab = *setup.web.open_tabs().last().unwrap();
        let calls = setup.web.calls(tab);
        assert!(
            calls.iter().any(|call| call.contains("typed.example")),
            "{template}: {calls:?}"
        );
        setup.web.set_text(tab, "One needle.");
        press_keys("cmd-f", cx);
        cx.simulate_input("needle");
        wait_until_saves_are_noticed(cx);
        assert!(!setup.web.highlights(tab).is_empty(), "{template}");
        assert_eq!(setup.ask_for_problems(cx).1, 0, "{template}");
    }
}
