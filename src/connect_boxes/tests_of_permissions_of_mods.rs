//! What mods can only do with a line in their `mod.json`: open web pages, read what pages say
//! and fetch. The errors matter most, because an agent fixes an old config with them.

use super::{tests::*, tests_of_floating_panels::*};
use crate::{fake_web_engine::make_icon_file, temporary_folder::TemporaryFolder};
use gpui::{TestAppContext, VisualTestContext, px, size};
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

/// A view that shows four images from websites, one for each way to give a size, and says each
/// time that its code runs.
const SHOWS_IMAGES: &str = r#"
import { View } from "gpui-kit";
import { v_flex } from "gpui-base";
import { Image } from "core/ui";
export default class extends View {
  render() {
    console.log("ran");
    return v_flex().items_start()
      .child(Image.new("https://i.example/none"))
      .child(Image.new("https://i.example/width").w(40))
      .child(Image.new("https://i.example/height").h(20))
      .child(Image.new("https://i.example/both").w(40).h(10));
  }
}"#;

fn write_wide_picture() -> Vec<u8> {
    let mut file = std::io::Cursor::new(Vec::new());
    image::RgbImage::new(200, 50)
        .write_to(&mut file, image::ImageFormat::Png)
        .unwrap();
    file.into_inner()
}

/// It could tell someone which images the user's Mac can get, or when. So its code doesn't run,
/// nothing that it draws moves, and no message takes away some of its panel.
#[gpui::test]
fn a_mod_can_not_find_out_whether_an_image_from_a_website_came(cx: &mut TestAppContext) {
    let folder = TemporaryFolder::new();
    write_mod_in(&folder, "vertical-tabs", SHOWS_IMAGES);
    let list = r#", "websitesThisModMayShowImagesFrom": ["https://i.example/"]"#;
    folder.write(DESCRIPTION, &describe(list));
    let (setup, cx) = open_in(folder, cx);
    let gray_boxes = [
        "gray box of image https://i.example/none",
        "gray box of image https://i.example/width",
        "gray box of image https://i.example/height",
        "gray box of image https://i.example/both",
    ];
    let before = gray_boxes.map(|name| bounds_of(name, cx));
    let sizes = [(16., 16.), (40., 40.), (20., 20.), (40., 10.)];
    assert_eq!(
        before.map(|it| it.size),
        sizes.map(|(width, height)| size(px(width), px(height)))
    );
    let panel = bounds_of("mod-contents", cx);
    setup.take_problems();

    let icons = &setup.web.icons;
    for address in ["https://i.example/none", "https://i.example/both"] {
        icons.answer(address, Err("the answer was 404".into()));
        cx.run_until_parked();
    }
    icons.answer("https://i.example/width", Ok(write_wide_picture()));
    icons.answer("https://i.example/height", Ok(make_icon_file([255, 0, 0])));
    cx.run_until_parked();
    let after = [
        gray_boxes[0],
        "image https://i.example/width",
        "image https://i.example/height",
        gray_boxes[3],
    ];
    assert_eq!(after.map(|name| bounds_of(name, cx)), before);
    assert_eq!(bounds_of("mod-contents", cx), panel);
    assert!(cx.debug_bounds("mod-problems").is_none());
    let said = setup.take_problems();
    assert!(
        !said.iter().any(|said| said.ends_with("info: ran")),
        "{said:?}"
    );
    // An agent still finds out what is wrong.
    let (text, exit_code) = setup.ask_for_problems(cx);
    let warning = "the image https://i.example/none can't be shown: the answer was 404";
    assert!(exit_code == 0 && text.contains(warning), "{text}");
}

/// The other list says nothing about images, and this one nothing about `fetch`.
#[gpui::test]
fn an_image_needs_a_line_of_its_own(cx: &mut TestAppContext) {
    let folder = TemporaryFolder::new();
    write_mod_in(&folder, "vertical-tabs", SHOWS_IMAGES);
    let other = r#", "websitesThisModMayFetchFrom": ["https://i.example/"]"#;
    folder.write(DESCRIPTION, &describe(other));
    let (setup, cx) = open_in(folder, cx);
    let (text, exit_code) = setup.ask_for_problems(cx);
    let expected = r#"an image from https://i.example needs "https://i.example/" in "websitesThisModMayShowImagesFrom" of this mod's mod.json"#;
    assert!(exit_code == 1 && text.contains(expected), "{text}");
    assert!(setup.web.icons.take_asked().is_empty());
    // All of the mod still draws.
    assert!(
        cx.debug_bounds("gray box of image https://i.example/both")
            .is_some()
    );

    let line = r#", "websitesThisModMayShowImagesFrom": ["https://i.example/"]"#;
    setup.folder.write(DESCRIPTION, &describe(line));
    wait_until_saves_are_noticed(cx);
    assert_eq!(setup.ask_for_problems(cx).1, 0);
    assert_eq!(setup.web.icons.take_asked().len(), 4);

    // Only a view mod draws, so for the others the line is a mistake.
    for (kind, expected) in [
        ("data", "it draws nothing"),
        ("site", "load their own images"),
    ] {
        let entry = match kind {
            "data" => r#", "entry": "main.js", "core": "1""#,
            _ => "",
        };
        let description = format!(r#"{{ "type": "{kind}"{entry}{line} }}"#);
        setup
            .folder
            .write("setup/configs/test/mods/other/mod.json", &description);
        setup
            .folder
            .write("setup/configs/test/mods/other/main.js", "");
        let (text, _) = setup.ask_for_problems(cx);
        assert!(text.contains(expected), "{text}");
    }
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
        (
            r#", "websitesThisModMayShowImagesFrom": ["https://127.0.0.1/"]"#,
            r#""https://127.0.0.1/" in "websitesThisModMayShowImagesFrom" isn't allowed"#,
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
