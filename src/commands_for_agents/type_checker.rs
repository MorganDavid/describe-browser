//! Finds mistakes in code that hasn't run yet, such as a misspelled function in
//! a click. It runs TypeScript's checker with Node, over your mods and the types
//! that the browser wrote beside them. Mods need neither to run.

use std::{
    io::ErrorKind,
    path::Path,
    process::{Command, Output},
};

/// The browser wrote these, so they have no mistakes of yours. But they run actions of app mods,
/// and the config may have changed those.
const NOT_YOURS: [&str; 2] = ["reference/component-library/", "reference/app-mods/"];

#[derive(Debug, PartialEq)]
pub enum TypeCheck {
    /// Each names the file, line and column. Empty if all is well.
    Mistakes(Vec<String>),
    /// Why nothing was checked.
    Skipped(String),
}

pub fn check_types(setup_folder: &Path, typescript_folder: &Path) -> TypeCheck {
    check_types_with("node", setup_folder, typescript_folder)
}

fn check_types_with(node: &str, setup_folder: &Path, typescript_folder: &Path) -> TypeCheck {
    let checker = typescript_folder.join("lib/tsc.js");
    if !checker.is_file() {
        return TypeCheck::Skipped(
            "this copy of the browser came without TypeScript. `run.sh` adds it, and needs the \
             internet the first time"
                .into(),
        );
    }
    let settings = setup_folder.join("jsconfig.json");
    if !settings.is_file() || !setup_folder.join("reference/api/gpui.d.ts").is_file() {
        return TypeCheck::Skipped(format!(
            "there are no types in {}. The browser writes them when it starts",
            setup_folder.display()
        ));
    }
    let output = Command::new(node)
        .arg(checker)
        .args(["--pretty", "false", "--project"])
        .arg(settings)
        // It names files relative to this.
        .current_dir(setup_folder)
        .output();
    match output {
        Ok(output) => read_output(&output, setup_folder),
        Err(error) if error.kind() == ErrorKind::NotFound => TypeCheck::Skipped(
            "Node isn't installed, or isn't in PATH. TypeScript's checker needs it".into(),
        ),
        Err(error) => TypeCheck::Skipped(format!("Node could not be started: {error}")),
    }
}

fn read_output(output: &Output, setup_folder: &Path) -> TypeCheck {
    if output.status.success() {
        return TypeCheck::Mistakes(Vec::new());
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let mut mistakes: Vec<String> = Vec::new();
    let mut is_yours = true;
    let mut left_some_out = false;
    for line in text.lines() {
        // A line that begins with a space is more about the mistake before it.
        if !line.starts_with(' ') {
            is_yours = !NOT_YOURS.iter().any(|folder| line.starts_with(folder));
        }
        if !is_yours {
            left_some_out = true;
            continue;
        }
        match mistakes.last_mut() {
            Some(mistake) if line.starts_with(' ') => {
                mistake.push('\n');
                mistake.push_str(line);
            }
            _ if line.contains("): error TS") => {
                mistakes.push(setup_folder.join(line).display().to_string());
            }
            _ if line.contains("error TS") => mistakes.push(line.into()),
            _ => {}
        }
    }
    if mistakes.is_empty() && !left_some_out {
        let errors = String::from_utf8_lossy(&output.stderr);
        return TypeCheck::Skipped(format!(
            "TypeScript's checker failed: {}{}",
            text.trim(),
            errors.trim()
        ));
    }
    TypeCheck::Mistakes(mistakes)
}

/// The mistakes in the config in use, for tests of other boxes.
#[cfg(test)]
pub fn check_types_of_config_for_tests(setup_folder: &Path) -> Vec<String> {
    match check_types(setup_folder, &tests::get_typescript()) {
        TypeCheck::Mistakes(mistakes) => mistakes,
        TypeCheck::Skipped(why) => panic!("{why}"),
    }
}

/// These need Node, and the internet the first time.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{mod_finder::ModFinder, temporary_folder::TemporaryFolder};
    use gpui::TestAppContext;
    use std::path::PathBuf;

    pub(super) fn get_typescript() -> PathBuf {
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("get-typescript.sh");
        let output = Command::new(script).output().unwrap();
        let errors = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{errors}");
        String::from_utf8(output.stdout).unwrap().trim().into()
    }

    /// A setup folder with the types that the browser writes.
    fn write_setup(cx: &mut TestAppContext) -> TemporaryFolder {
        let folder = TemporaryFolder::new();
        folder.write("settings.json", r#"{ "config": "test" }"#);
        std::fs::create_dir_all(folder.path().join("configs/test/mods")).unwrap();
        let types = crate::connect_boxes::types_for_mods(cx);
        let library = Path::new(env!("CARGO_MANIFEST_DIR")).join("component-library");
        let library = std::fs::read_dir(library).unwrap().flatten().map(|file| {
            let name = file.file_name().to_string_lossy().into_owned();
            (name, std::fs::read_to_string(file.path()).unwrap())
        });
        let library: Vec<_> = library.collect();
        let library = library.iter().map(|(name, code)| (&**name, &**code));
        ModFinder::new(folder.path().into(), folder.path().join("shipped"))
            .write_reference_folder(&types, &library.collect::<Vec<_>>())
            .unwrap();
        folder
    }

    fn list_data_mods(folder: &TemporaryFolder) {
        let finder = ModFinder::new(folder.path().into(), folder.path().join("shipped"));
        finder.describe_installed_mods_for_editors().unwrap();
    }

    /// Copies these folders of mods into the config of the setup.
    fn copy_mods(folder: &TemporaryFolder, all_mods: &[&str]) {
        for mods in all_mods {
            let mods = Path::new(env!("CARGO_MANIFEST_DIR")).join(mods);
            let mut copy = Command::new("cp");
            copy.arg("-RL")
                .arg(mods)
                .arg(folder.path().join("configs/test"));
            assert!(copy.status().unwrap().success());
        }
    }

    /// Its mods have the names of those in `test-config/`, so they are checked on their own.
    #[gpui::test]
    fn the_templates_have_no_mistakes(cx: &mut TestAppContext) {
        for template in ["vertical-tabs", "horizontal-tabs"] {
            let folder = write_setup(&mut cx.new_app());
            copy_mods(&folder, &[&format!("templates/{template}/mods")]);
            // They use the app's data mods.
            let built_in = Path::new(env!("CARGO_MANIFEST_DIR")).join("mods");
            for copy in ["shipped/mods", "reference/app-mods"] {
                std::fs::create_dir_all(folder.path().join(copy)).unwrap();
                let mut command = Command::new("cp");
                command
                    .arg("-R")
                    .arg(built_in.join("."))
                    .arg(folder.path().join(copy));
                assert!(command.status().unwrap().success());
            }
            list_data_mods(&folder);
            let code = folder.path().join("configs/test/mods").join(template);
            assert!(code.join("main.js").is_file());
            let result = check_types(folder.path(), &get_typescript());
            assert_eq!(result, TypeCheck::Mistakes(Vec::new()), "{template}");
        }
    }

    #[gpui::test]
    fn the_shipped_mods_and_the_examples_have_no_mistakes(cx: &mut TestAppContext) {
        let folder = write_setup(cx);
        copy_mods(
            &folder,
            &[
                "examples/bookmarks-test/configs/bookmarks-test/mods",
                "test-config/configs/checklist/mods",
                // Last, because the others link to these.
                "mods",
            ],
        );
        // As if you had copied all of them, because mistakes in the library itself aren't told.
        let library = Path::new(env!("CARGO_MANIFEST_DIR")).join("component-library");
        let mut copy = Command::new("cp");
        copy.arg("-R")
            .arg(library)
            .arg(folder.path().join("configs/test/mods"));
        assert!(copy.status().unwrap().success());
        list_data_mods(&folder);
        for name in [
            "component-library-panel",
            "config-images-panel",
            "redraw-counter-panel",
            "address-bar",
            "search-box",
            "vertical-tabs",
            "tab-organizer",
            "history",
            "tab-opener",
            "bookmarks",
            "bookmarks-panel",
            "hook-log",
            "hook-log-panel",
            "hooks-checklist",
            "checklist-panel",
            "theme-toggle-panel",
        ] {
            let code = folder
                .path()
                .join("configs/test/mods")
                .join(name)
                .join("main.js");
            assert!(code.is_file(), "{name}");
        }
        let result = check_types(folder.path(), &get_typescript());
        assert_eq!(result, TypeCheck::Mistakes(Vec::new()));
    }

    #[gpui::test]
    fn mistakes_are_found_in_code_that_has_not_run(cx: &mut TestAppContext) {
        let folder = write_setup(cx);
        let code = r#"import { View, div } from "gpui-kit";
import { getOpenTabs, showTabs } from "core/tabs";
export default class Tabs extends View {
  render(cx) {
    return div().children(getOpenTabs().map((tab) =>
      div().id(tab.id).child(tab.titel).on_click(() => this.shwo(tab))));
  }
  show(tab) {}
}"#;
        folder.write("configs/test/mods/tabs/main.js", code);
        let TypeCheck::Mistakes(mistakes) = check_types(folder.path(), &get_typescript()) else {
            panic!("it was skipped");
        };
        let file = folder.path().join("configs/test/mods/tabs/main.js");
        for expected in ["showTabs", "titel", "shwo"] {
            let mistake = mistakes.iter().find(|mistake| mistake.contains(expected));
            assert!(
                mistake
                    .unwrap()
                    .starts_with(&format!("{}(", file.display())),
                "{mistakes:?}"
            );
        }
        assert_eq!(mistakes.len(), 3, "{mistakes:?}");
    }

    /// Its code runs in websites, so it uses `document` and not our types.
    #[gpui::test]
    fn the_code_of_a_site_mod_is_not_checked(cx: &mut TestAppContext) {
        let folder = write_setup(cx);
        folder.write("configs/test/mods/hide/mod.json", r#"{ "type": "site" }"#);
        folder.write("configs/test/mods/hide/manifest.json", "{}");
        folder.write(
            "configs/test/mods/hide/a/content.js",
            "document.title; const top = 5;",
        );
        folder.write("configs/test/mods/hide-2/main.js", "document.title;");
        list_data_mods(&folder);
        let TypeCheck::Mistakes(mistakes) = check_types(folder.path(), &get_typescript()) else {
            panic!("it was skipped");
        };
        assert_eq!(mistakes.len(), 1, "{mistakes:?}");
        assert!(
            mistakes[0].contains("configs/test/mods/hide-2/main.js"),
            "{mistakes:?}"
        );
    }

    #[gpui::test]
    fn mistakes_between_a_view_and_a_data_mod_are_found(cx: &mut TestAppContext) {
        let folder = write_setup(cx);
        let describe = r#"{"type": "data", "entry": "main.js", "core": "1"}"#;
        let mut expected_mistakes_in_deciders = Vec::new();
        for (name, code) in [
            (
                "notes",
                r#"/** @typedef {{ id: string, text: string }} Note */
/** @type {Note[]} */
const notes = [];
/** @satisfies {import("core/data").DataMod} */
const dataMod = {
  queries: {
    list: () => notes,
    /** @param {{ text: string }} options */
    find: async ({ text }) => notes.filter((note) => note.text === text),
  },
  actions: { add({ text }) { return { id: "", text }; }, clear() {} },
};
export default dataMod;"#,
            ),
            (
                "misspelled",
                r#"/** @satisfies {import("core/data").DataMod} */
const dataMod = { querys: {} };
export default dataMod;"#,
            ),
            (
                "listener",
                r#"/** @satisfies {import("core/data").DataMod} */
const dataMod = {
  events: {
    "tab.onClose"({ tab, wasShown }) { return tab.title.length > 0 && wasShown ? undefined : undefined; },
    "tab.onShow"({ tab }) {},
    "tab.onOpne"() {},
  },
};
export default dataMod;"#,
            ),
            (
                "decider",
                r#"/** @satisfies {import("core/data").DataMod} */
const dataMod = {
  decisions: {
    "link.onPressDecision"({ url }) { return { where: "newTabs", url }; },
    async "tab.onCloseDecision"({ closingTab }) { return 5; },
  },
};
export default dataMod;"#,
            ),
            (
                "fine-decider",
                r#"/** @satisfies {import("core/data").DataMod} */
const dataMod = {
  decisions: {
    "link.onPressDecision"({ url, modifiers, defaultWhere }) {
      if (modifiers.includes("cmd")) return { where: defaultWhere, url };
      if (url.includes("video")) return { where: "nowhere" };
      if (modifiers.includes("shift")) {
        return { where: "backgroundTab", url, newHiddenTabKind: "glance", newTabIsLeftOutOfTabLists: true };
      }
    },
    async "tab.onCloseDecision"({ closingTab }) { return closingTab.openerId; },
  },
};
export default dataMod;"#,
            ),
        ] {
            folder.write(&format!("configs/test/mods/{name}/mod.json"), describe);
            folder.write(&format!("configs/test/mods/{name}/main.js"), code);
        }
        // Each in a mod of its own, because TypeScript finds only one mistake in a function.
        let wrong_answers_about_new_tabs = [
            r#"{ where: "newTab", url, newHiddenTabKind: 1 }"#,
            r#"{ where: "newTab", url, newTabIsLeftOutOfTabLists: "yes" }"#,
        ];
        for (number, answer) in wrong_answers_about_new_tabs.iter().enumerate() {
            let code = format!(
                r#"/** @satisfies {{import("core/data").DataMod}} */
const dataMod = {{
  decisions: {{
    "link.onPressDecision"({{ url }}) {{ return {answer}; }},
  }},
}};
export default dataMod;"#
            );
            let name = format!("decider-of-new-tabs-{number}");
            folder.write(&format!("configs/test/mods/{name}/mod.json"), describe);
            folder.write(&format!("configs/test/mods/{name}/main.js"), &code);
            expected_mistakes_in_deciders.push(format!("configs/test/mods/{name}/main.js(4,"));
        }
        let view = r#"import { runAction } from "core/actions";
import { readFromDataMod } from "core/data";
export async function fine() {
  readFromDataMod("notes", "list").data.map((note) => note.text);
  readFromDataMod("notes", "find", { text: "a" }).data[0].id;
  (await runAction("notes.add", { text: "a" })).id;
  runAction("notes.clear");
}
export function wrong() {
  readFromDataMod("note", "list");
  readFromDataMod("notes", "lists");
  readFromDataMod("notes", "list").data[0].txt;
  readFromDataMod("notes", "find", { text: 1 });
  readFromDataMod("notes", "find");
  runAction("notes.find", { text: "a" });
}"#;
        folder.write("configs/test/mods/panel/main.js", view);
        // It runs its own action from that action, so the types mustn't go in circles.
        let view_with_actions = r#"import { View, div } from "gpui-kit";
import { runAction } from "core/actions";
export default class Mine extends View {
  actions = {
    /** @param {{ size: number }} options */
    grow: ({ size }) => runAction("with.dots.grow", { size: size - 1 }),
    stop() {},
  };
  render() { return div(); }
}
export async function fine() {
  await runAction("with.dots.stop");
  await runAction("with.dots.hidePanel");
  await runAction("with.dots.openFloatingPanel");
  await runAction("browser.zoomIn");
}
export async function wrong() {
  await runAction("with.dots.grow", { size: "1" });
  await runAction("with.dots.grow");
  await runAction("with.dots.shrink");
  (await runAction("with.dots.grow", { size: 1 })).length;
  await runAction("browser.quit");
  await runAction("notes.hidePanel");
  await runAction("nobody.hidePanel");
}"#;
        folder.write(
            "configs/test/mods/with.dots/mod.json",
            r#"{ "type": "view", "entry": "main.js", "core": "1" }"#,
        );
        folder.write("configs/test/mods/with.dots/main.js", view_with_actions);
        list_data_mods(&folder);
        let TypeCheck::Mistakes(mistakes) = check_types(folder.path(), &get_typescript()) else {
            panic!("it was skipped");
        };
        let mut expected: Vec<_> = (10..=15)
            .map(|line| format!("panel/main.js({line},"))
            .collect();
        expected.extend((18..=24).map(|line| format!("with.dots/main.js({line},")));
        expected.push("misspelled/main.js(2,".into());
        expected.push("listener/main.js(5,".into());
        expected.push("listener/main.js(6,".into());
        expected.push("configs/test/mods/decider/main.js(4,".into());
        expected.push("configs/test/mods/decider/main.js(5,".into());
        expected.extend(expected_mistakes_in_deciders);
        for expected in &expected {
            let found = mistakes.iter().any(|mistake| mistake.contains(expected));
            assert!(found, "{expected} {mistakes:?}");
        }
        assert_eq!(mistakes.len(), expected.len(), "{mistakes:?}");
    }

    #[gpui::test]
    fn it_says_why_nothing_was_checked(cx: &mut TestAppContext) {
        let folder = write_setup(cx);
        let typescript = get_typescript();
        let empty = TemporaryFolder::new();
        for (result, expected) in [
            (
                check_types_with("no-such-node", folder.path(), &typescript),
                "Node isn't installed",
            ),
            (
                check_types(folder.path(), empty.path()),
                "without TypeScript",
            ),
            (check_types(empty.path(), &typescript), "no types in"),
            // Something else that fails.
            (
                check_types_with("false", folder.path(), &typescript),
                "checker failed",
            ),
        ] {
            let TypeCheck::Skipped(reason) = result else {
                panic!("{result:?}");
            };
            assert!(reason.contains(expected), "{reason}");
        }
    }
}
