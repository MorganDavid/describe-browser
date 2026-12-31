//! The schemas tell agents and editors what a JSON file can have. Our own code decides. These
//! give both the same files, so that a schema can't promise something else.

use super::tests::*;
use crate::temporary_folder::TemporaryFolder;
use gpui::{TestAppContext, VisualTestContext};
use jsonschema::Validator;
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
};

fn repository() -> PathBuf {
    env!("CARGO_MANIFEST_DIR").into()
}

fn read_json(file: &Path) -> Value {
    let text = fs::read_to_string(file).unwrap();
    serde_json::from_str(&text).unwrap_or_else(|error| panic!("{}: {error}", file.display()))
}

fn read_schema(name: &str) -> (Value, Validator) {
    let schema = read_json(&repository().join(format!("schemas/{name}.schema.json")));
    let validator = jsonschema::validator_for(&schema).unwrap();
    (schema, validator)
}

/// Writes the file and returns whether the browser has anything to say about it, also if
/// that is only a warning.
fn browser_complains(
    setup: &Setup,
    file: &str,
    contents: &Value,
    cx: &mut VisualTestContext,
) -> bool {
    let path = format!("setup/{file}");
    setup.folder.write(&path, &contents.to_string());
    let (text, _) = setup.ask_for_problems(cx);
    let problems = text.split("Running now:").next().unwrap();
    problems.contains(&path)
}

/// `good` is fine for both, and `bad` for neither. `bad_for_us` is fine for the schema,
/// because it can't know. `bad_for_schema` is what only the schema complains about.
struct Files {
    schema: &'static str,
    file: &'static str,
    good: Vec<Value>,
    bad: Vec<Value>,
    bad_for_us: Vec<Value>,
    bad_for_schema: Vec<Value>,
}

fn compare(files: Files, cx: &mut TestAppContext) {
    let folder = TemporaryFolder::new();
    folder.write("setup/configs/test/mods/mine/main.js", "export default {};");
    let (setup, cx) = open_in(folder, cx);
    let (schema, validator) = read_schema(files.schema);
    let examples = schema["examples"].as_array().cloned().unwrap_or_default();
    for (contents, fits_schema, fits_browser) in []
        .into_iter()
        .chain(files.good.into_iter().map(|it| (it, true, true)))
        .chain(files.bad.into_iter().map(|it| (it, false, false)))
        .chain(files.bad_for_us.into_iter().map(|it| (it, true, false)))
        .chain(files.bad_for_schema.into_iter().map(|it| (it, false, true)))
    {
        assert_eq!(validator.is_valid(&contents), fits_schema, "{contents}");
        let complains = browser_complains(&setup, files.file, &contents, cx);
        assert_eq!(!complains, fits_browser, "{contents}");
    }
    // What the examples use.
    for name in ["notes", "bookmarks-list"] {
        setup.write_mod(name, &test_mod("", ""));
    }
    let theme = setup
        .folder
        .read("setup/reference/defaults/themes/default-dark.json");
    setup
        .folder
        .write("setup/configs/test/themes/my-dark.json", &theme);
    setup
        .folder
        .write("setup/configs/my-config/config.json", "{}");
    assert!(!examples.is_empty());
    for example in examples {
        assert!(validator.is_valid(&example), "{example}");
        // Those need a `manifest.json` too, or a folder with another name.
        if example["type"] != "site" && example["use"].is_null() {
            let complains = browser_complains(&setup, files.file, &example, cx);
            assert!(!complains, "{example}");
        }
    }
}

#[gpui::test]
fn the_schema_of_layouts_agrees_with_the_browser(cx: &mut TestAppContext) {
    let with = |more: Value| {
        let mut layout =
            json!({ "row": [{ "mod": "vertical-tabs", "size": 240 }, { "pages": true }] });
        let more = more.as_object().unwrap().clone();
        layout.as_object_mut().unwrap().extend(more);
        layout
    };
    let floating = |panel: Value| with(json!({ "floating": [panel] }));
    let menu_item = |item: Value| with(json!({ "menu": { "tabs": [item] } }));
    let entry = |entry: Value| json!({ "row": [entry, { "pages": true }] });
    let files = Files {
        schema: "layout",
        file: "configs/test/layout.json",
        good: vec![
            with(json!({ "$schema": "../../reference/schemas/layout.schema.json" })),
            json!({ "pages": true }),
            json!({ "column": [{ "row": [{ "mod": "vertical-tabs" }], "size": 100 }, { "pages": true }] }),
            entry(
                json!({ "mod": "vertical-tabs", "id": "a", "size": 200, "min": 100, "max": 300,
                "resizable": false, "hidden": true, "autoShowOnHoverIfHidden": true }),
            ),
            floating(
                json!({ "mod": "downloads-list", "width": 380, "height": 480,
                "position": "topRight", "closeOnClickOutside": false, "id": "a" }),
            ),
            floating(json!({ "mod": "search-box", "frameless": true })),
            entry(json!({ "terminalId": "main", "size": 300, "hidden": true,
                "autoShowOnHoverIfHidden": true })),
            menu_item(json!({ "title": "New Tab", "action": "tab-opener.openNewTab" })),
            menu_item(
                json!({ "title": "Open", "action": "tab-opener.openTypedText",
                "arguments": { "text": "example.com" } }),
            ),
        ],
        bad: vec![
            json!({}),
            json!([]),
            json!({ "row": [] }),
            with(json!({ "pages": true })),
            with(json!({ "colour": "red" })),
            entry(json!({ "mod": "vertical-tabs", "width": 200 })),
            entry(json!({ "mod": "vertical-tabs", "size": "200" })),
            entry(json!({ "mod": "vertical-tabs", "size": -1 })),
            entry(json!({ "mod": "vertical-tabs", "floating": [] })),
            entry(json!({ "mod": "vertical-tabs", "autoShowOnHoverIfHidden": "yes" })),
            entry(json!({ "row": [{ "mod": "vertical-tabs" }], "autoShowOnHoverIfHidden": true })),
            entry(json!({ "terminalId": "" })),
            entry(json!({ "terminalId": "main", "mod": "vertical-tabs" })),
            entry(json!({ "terminalId": "main", "command": "vim" })),
            floating(json!({ "terminalId": "main", "width": 380, "height": 480 })),
            floating(json!({ "mod": "downloads-list" })),
            floating(json!({ "mod": "downloads-list", "width": 380 })),
            floating(json!({ "mod": "downloads-list", "width": 0, "height": 480 })),
            floating(json!({ "width": 380, "height": 480 })),
            floating(
                json!({ "mod": "downloads-list", "width": 380, "height": 480, "position": "middle" }),
            ),
            floating(json!({ "mod": "search-box", "frameless": true, "width": 380 })),
            menu_item(json!({ "title": "New Tab" })),
            menu_item(json!({ "title": " ", "action": "tab-opener.openNewTab" })),
            menu_item(
                json!({ "title": "New Tab", "action": "tab-opener.openNewTab", "arguments": 5 }),
            ),
            menu_item(
                json!({ "title": "New Tab", "action": "tab-opener.openNewTab", "key": "cmd-t" }),
            ),
            with(json!({ "menu": { "view": [] } })),
        ],
        bad_for_us: vec![
            // Two with one ID.
            json!({ "row": [{ "mod": "vertical-tabs" }, { "mod": "vertical-tabs" }, { "pages": true }] }),
            json!({ "row": [{ "pages": true }, { "pages": true }] }),
            json!({ "row": [{ "terminalId": "a" }, { "terminalId": "a" }, { "pages": true }] }),
            entry(json!({ "mod": "vertical-tabs", "min": 300, "max": 100 })),
        ],
        bad_for_schema: vec![],
    };
    compare(files, cx);
}

#[gpui::test]
fn the_schema_of_shortcuts_agrees_with_the_browser(cx: &mut TestAppContext) {
    // Off, because the layout of this test has no place for what they open.
    let with = |key: &str, runs: Value| {
        let mut file = json!({ "cmd-t": null, "cmd-f": null, "cmd-shift-j": null });
        file[key] = runs;
        file
    };
    let key = |key: &str| with(key, json!("browser.zoomIn"));
    let good_keys = [
        "cmd-b",
        "ctrl-b",
        "cmd-ctrl-alt-shift-b",
        "shift-cmd-b",
        "cmd-shift-q",
        "alt-cmd-left",
        "cmd-shift-left",
        "cmd-{",
        "cmd--",
        "cmd-+",
        "cmd-alt-1",
        "f1",
        "f35",
        "shift-f5",
        "cmd-f5",
        "cmd-pageup",
        "cmd-insert",
        "mouse-back",
        "mouse-forward",
    ];
    let bad_keys = [
        "b",
        "alt-b",
        "shift-left",
        "tab",
        "cmd",
        "cmd-",
        "cmd-B",
        "cmd-shift-[",
        "cmd-shift-1",
        "f0",
        "f36",
        "cmd-f36",
        "option-b",
        "cmd-q",
        "cmd-c",
        "cmd-a",
        "cmd-k cmd-b",
        "cmd-mouse-back",
        "mouse-middle",
        "cmd-return",
        "",
    ];
    let files = Files {
        schema: "shortcuts",
        file: "configs/test/shortcuts.json",
        good: good_keys
            .map(key)
            .into_iter()
            .chain([
                with(
                    "$schema",
                    json!("../../reference/schemas/shortcuts.schema.json"),
                ),
                with("cmd-r", json!(null)),
                with(
                    "shortcutsThatAlsoWorkInsideTerminals",
                    json!(["ctrl-tab", "ctrl-shift-tab", "ctrl-alt-[", "f5"]),
                ),
                with("shortcutsThatAlsoWorkInsideTerminals", json!([])),
                with("cmd-b", json!({ "action": "browser.zoomIn" })),
                with(
                    "cmd-b",
                    json!({ "action": "tab-opener.openTypedText", "arguments": { "text": "a" } }),
                ),
            ])
            .collect(),
        bad: bad_keys
            .map(key)
            .into_iter()
            .chain([
                with("cmd-b", json!(5)),
                with("shortcutsThatAlsoWorkInsideTerminals", json!("ctrl-tab")),
                with("shortcutsThatAlsoWorkInsideTerminals", json!(["cmd-w"])),
                with("shortcutsThatAlsoWorkInsideTerminals", json!(["tab"])),
                with(
                    "shortcutsThatAlsoWorkInsideTerminals",
                    json!(["mouse-back"]),
                ),
                with("shortcutsThatAlsoWorkInsideTerminals", json!([5])),
                with("cmd-b", json!("zoomIn")),
                with("cmd-b", json!({ "arguments": {} })),
                with(
                    "cmd-b",
                    json!({ "action": "browser.zoomIn", "arguments": [1] }),
                ),
                with("cmd-b", json!({ "action": "browser.zoomIn", "with": {} })),
            ])
            .collect(),
        bad_for_us: vec![
            with("cmd-b", json!("browser.quit")),
            key("cmd-cmd-b"),
            with("cmd-b", json!("tab-opener.openTypedText")),
            json!({ "cmd-t": null, "cmd-f": null, "cmd-shift-j": null,
                "cmd-alt-b": "browser.zoomIn", "alt-cmd-b": "browser.zoomIn" }),
        ],
        bad_for_schema: vec![],
    };
    compare(files, cx);
}

#[gpui::test]
fn the_schema_of_settings_agrees_with_the_browser(cx: &mut TestAppContext) {
    let files = Files {
        schema: "settings",
        file: "settings.json",
        good: vec![
            json!({ "$schema": "./reference/schemas/settings.schema.json", "config": "test" }),
            json!({ "config": "test", "siteMods": { "neverOn": ["mybank.com", "münchen.de", "10.0.0.1"] } }),
            json!({ "config": "test", "tabs": { "unloadTabsNotShownForMinutes": 30, "maximumLoadedTabs": 10 } }),
            json!({ "config": "test", "tabs": { "unloadTabsNotShownForMinutes": null, "maximumLoadedTabs": null } }),
            json!({ "config": "test", "tabs": {} }),
        ],
        bad: vec![
            json!({ "siteMods": {} }),
            json!({ "config": "test", "themes": {} }),
            json!({ "config": "test", "theme": { "dark": "default-light" } }),
            json!({ "config": 1 }),
            json!({ "config": "test", "siteMods": { "never": [] } }),
            json!({ "config": "test", "siteMods": { "neverOn": "mybank.com" } }),
            json!({ "config": "test", "siteMods": { "neverOn": ["https://mybank.com/"] } }),
            json!({ "config": "test", "siteMods": { "neverOn": ["*.mybank.com"] } }),
            json!({ "config": "test", "tabs": { "maximumLoadedTabs": 0 } }),
            json!({ "config": "test", "tabs": { "maximumLoadedTabs": "25" } }),
            json!({ "config": "test", "tabs": { "unloadTabsNotShownForMinutes": -1 } }),
            json!({ "config": "test", "tabs": { "unloadAfterMinutes": 60 } }),
        ],
        bad_for_us: vec![
            json!({ "config": "nowhere" }),
            json!({ "config": "../test" }),
        ],
        bad_for_schema: vec![],
    };
    compare(files, cx);
}

#[gpui::test]
fn the_schema_of_configs_agrees_with_the_browser(cx: &mut TestAppContext) {
    let files = Files {
        schema: "config",
        file: "configs/test/config.json",
        good: vec![
            json!({ "$schema": "../../reference/schemas/config.schema.json" }),
            json!({ "name": "Mine", "description": "Tabs on the left." }),
            json!({ "theme": { "light": "default-light", "dark": "default-dark" } }),
            json!({ "theme": { "dark": "default-light" } }),
        ],
        bad: vec![
            json!({ "themes": {} }),
            json!({ "theme": "default-dark" }),
            json!({ "theme": { "night": "default-dark" } }),
        ],
        bad_for_us: vec![json!({ "theme": { "dark": "nowhere" } })],
        bad_for_schema: vec![json!({ "name": 5 })],
    };
    compare(files, cx);
}

#[gpui::test]
fn the_schema_of_themes_agrees_with_the_browser(cx: &mut TestAppContext) {
    let colors = json!({ "background": "#ffffff", "foreground": "#1F1d1a", "primary": "#2f5bea" });
    let with_color = |name: &str, color: &str| {
        let mut colors = colors.clone();
        colors[name] = color.into();
        json!({ "colors": colors })
    };
    let with_font = |font: Value| json!({ "colors": colors, "font": font });
    let files = Files {
        schema: "theme",
        file: "configs/test/themes/default-light.json",
        good: vec![
            json!({ "$schema": "../../../reference/schemas/theme.schema.json", "colors": colors }),
            with_color("highlight_strong", "#ff9632"),
            with_font(json!({})),
            with_font(json!({ "size": 11 })),
            with_font(json!({ "family": "Inter", "size": 18 })),
        ],
        bad: vec![
            json!({}),
            json!({ "colors": { "background": "#ffffff", "foreground": "#1f1d1a" } }),
            with_color("accnt", "#ffffff"),
            with_color("accent", "white"),
            with_color("accent", "#fff"),
            with_color("accent", "#ffffff80"),
            with_font(json!({ "size": 10 })),
            with_font(json!({ "size": 19 })),
            with_font(json!({ "weight": 500 })),
            json!({ "colors": colors, "radius": 4 }),
        ],
        bad_for_us: vec![],
        bad_for_schema: vec![],
    };
    compare(files, cx);
}

#[gpui::test]
fn the_schema_of_mods_agrees_with_the_browser(cx: &mut TestAppContext) {
    let describe = |more: Value| {
        let mut file = json!({ "title": "Mine", "description": "It is mine.", "type": "data",
            "entry": "main.js", "core": "1" });
        for (name, value) in more.as_object().unwrap() {
            match value.is_null() {
                true => file.as_object_mut().unwrap().remove(name),
                false => file
                    .as_object_mut()
                    .unwrap()
                    .insert(name.clone(), value.clone()),
            };
        }
        file
    };
    let files = Files {
        schema: "mod",
        file: "configs/test/mods/mine/mod.json",
        good: vec![
            describe(json!({})),
            describe(json!({ "$schema": "../../../../reference/schemas/mod.schema.json" })),
            describe(json!({ "type": "view" })),
            describe(json!({ "enabled": true })),
            describe(json!({ "source": "https://example.com/a-mod" })),
            describe(json!({ "enabled": false })),
            describe(json!({ "permissions": [] })),
            describe(json!({ "permissions": ["tabs:open-any-page", "pages:read-text", "secrets"] })),
            describe(json!({ "websitesThisModMayFetchFrom": [
                "https://api.github.com/repos/", "https://example.com", "https://localhost:8443/a",
            ] })),
            describe(
                json!({ "type": "view", "websitesThisModMayShowImagesFrom": [
                "https://i.scdn.co/image/", "https://example.com:8443", "https://1.example.com",
                "https://localhost.example.com/",
            ] }),
            ),
        ],
        bad: vec![
            describe(json!({ "type": null })),
            describe(json!({ "type": "views" })),
            describe(json!({ "entry": null })),
            describe(json!({ "core": null })),
            describe(json!({ "title": 5 })),
            describe(json!({ "enabled": "no" })),
            describe(json!({ "permissions": ["site:access:all"] })),
            describe(json!({ "permissions": "pages:read-text" })),
            describe(json!({ "permissions": ["secrets:keep"] })),
            describe(json!({ "websitesThisModMayFetchFrom": "https://example.com/" })),
            describe(
                json!({ "type": "view", "websitesThisModMayShowImagesFrom": "https://example.com/" }),
            ),
            describe(
                json!({ "type": "view", "websitesThisModMayShowImagesFrom": ["http://example.com/"] }),
            ),
            describe(
                json!({ "type": "view", "websitesThisModMayShowImagesFrom": ["https://*.example.com/"] }),
            ),
            describe(
                json!({ "type": "view", "websitesThisModMayShowImagesFrom": ["https://10.0.0.1/a"] }),
            ),
            describe(
                json!({ "type": "view", "websitesThisModMayShowImagesFrom": ["https://10.0.0.1:8443"] }),
            ),
            describe(
                json!({ "type": "view", "websitesThisModMayShowImagesFrom": ["https://[::1]/"] }),
            ),
            describe(
                json!({ "type": "view", "websitesThisModMayShowImagesFrom": ["https://localhost:8443/"] }),
            ),
            describe(
                json!({ "type": "view", "websitesThisModMayShowImagesFrom": ["https://a.localhost/"] }),
            ),
            // Only a view mod draws.
            describe(json!({
                "type": "data", "websitesThisModMayShowImagesFrom": ["https://example.com/"],
            })),
            json!({
                "title": "A", "description": "B", "type": "site",
                "websitesThisModMayShowImagesFrom": ["https://example.com/"],
            }),
            describe(json!({ "websitesThisModMayFetchFrom": ["http://example.com/"] })),
            describe(json!({ "websitesThisModMayFetchFrom": ["example.com"] })),
            describe(json!({ "websitesThisModMayFetchFrom": ["https://*.example.com/"] })),
            describe(json!({ "websitesThisModMayFetchFrom": ["https://example.com/*"] })),
            describe(json!({ "websitesThisModMayFetchFrom": ["https://example.com/?a=b"] })),
            // A site mod has neither `entry` nor `core`.
            describe(json!({ "type": "site" })),
            // A link has nothing else.
            describe(json!({ "use": "core/history" })),
            json!({ "use": "history" }),
            json!({ "use": "core/history", "websitesThisModMayFetchFrom": [] }),
            json!({ "use": "core/history", "websitesThisModMayShowImagesFrom": [] }),
        ],
        // It can't know the name of the folder, or which mods the app has.
        bad_for_us: vec![
            describe(json!({ "entry": "../main.js" })),
            json!({ "use": "core/history" }),
            json!({ "use": "core/mine" }),
        ],
        // The browser works without these, but the list of mods looks bad.
        bad_for_schema: vec![
            describe(json!({ "title": null })),
            describe(json!({ "description": null })),
            describe(json!({ "author": "me" })),
        ],
    };
    compare(files, cx);
}

#[test]
fn the_files_in_this_repository_fit_their_schemas() {
    let mut files: Vec<(&str, PathBuf)> = Vec::new();
    files.push(("shortcuts", repository().join("shortcuts.json")));
    let configs = [
        "templates/vertical-tabs",
        "templates/horizontal-tabs",
        "templates/windows-98",
        "test-config/configs/checklist",
        "test-config/configs/checklist-other",
        "examples/bookmarks-test/configs/bookmarks-test",
    ];
    for config in configs {
        for name in ["layout", "shortcuts", "config"] {
            files.push((name, repository().join(config).join(format!("{name}.json"))));
        }
        let mods = fs::read_dir(repository().join(config).join("mods"))
            .unwrap()
            .flatten();
        files.extend(mods.map(|folder| ("mod", folder.path().join("mod.json"))));
    }
    for setup in ["test-config", "examples/bookmarks-test"] {
        files.push(("settings", repository().join(setup).join("settings.json")));
    }
    let list = |folder: &str| {
        let entries = fs::read_dir(repository().join(folder)).unwrap().flatten();
        entries.map(|entry| entry.path()).collect::<Vec<_>>()
    };
    files.extend(list("themes").into_iter().map(|theme| ("theme", theme)));
    let mods = list("mods").into_iter();
    files.extend(mods.map(|folder| ("mod", folder.join("mod.json"))));
    for example in list("example-mods") {
        let mods = fs::read_dir(example.join("mods")).unwrap().flatten();
        files.extend(mods.map(|folder| ("mod", folder.path().join("mod.json"))));
    }
    files.retain(|(_, file)| file.is_file());
    assert!(files.len() > 20);
    for (name, file) in files {
        let errors: Vec<_> = read_schema(name)
            .1
            .iter_errors(&read_json(&file))
            .map(|error| error.to_string())
            .collect();
        assert!(errors.is_empty(), "{}: {errors:?}", file.display());
    }
}

/// Lines of the built-in `shortcuts.json` that a template has, but does something else with.
/// See plans/37-ctrl-tab-in-recently-viewed-order-plan.md.
const LINES_THAT_TEMPLATES_CHANGE: [(&str, &str); 2] = [
    ("templates/vertical-tabs", "ctrl-tab"),
    ("templates/vertical-tabs", "ctrl-shift-tab"),
];

/// The browser never changes a config, so these have to be right in the templates already.
#[gpui::test]
fn the_templates_have_every_app_mod_and_every_shortcut(cx: &mut TestAppContext) {
    let (setup, _) = open(None, cx);
    let links = setup.folder.path().join("setup/reference/app-mod-links");
    let built_in = read_json(&repository().join("shortcuts.json"));
    for config in [
        "templates/vertical-tabs",
        "templates/horizontal-tabs",
        "test-config/configs/checklist",
        "test-config/configs/checklist-other",
        "examples/bookmarks-test/configs/bookmarks-test",
    ] {
        let config = repository().join(config);
        for link in fs::read_dir(&links).unwrap().flatten() {
            for file in ["mod.json", "AGENTS.md", "CLAUDE.md"] {
                let copy = config.join("mods").join(link.file_name()).join(file);
                let expected = fs::read_to_string(link.path().join(file)).unwrap();
                let text = fs::read_to_string(&copy).unwrap_or_default();
                assert_eq!(text, expected, "{}", copy.display());
            }
        }
        if config.starts_with(repository().join("templates")) {
            let shortcuts = read_json(&config.join("shortcuts.json"));
            for (key, action) in built_in.as_object().unwrap() {
                let is_changed_on_purpose = LINES_THAT_TEMPLATES_CHANGE
                    .iter()
                    .any(|(template, changed)| config.ends_with(template) && changed == key);
                if key == "$schema" {
                    continue;
                }
                let found = &shortcuts[key];
                assert!(!found.is_null(), "{key} in {}", config.display());
                if !is_changed_on_purpose {
                    assert_eq!(found, action, "{key} in {}", config.display());
                }
            }
        }
    }
}
