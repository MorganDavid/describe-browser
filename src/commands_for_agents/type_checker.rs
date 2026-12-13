//! Finds mistakes in code that hasn't run yet, such as a misspelled function in
//! a click. It runs TypeScript's checker with Node, over your mods and the types
//! that the browser wrote beside them. Mods need neither to run.

use std::{
    io::ErrorKind,
    path::Path,
    process::{Command, Output},
};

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
    if !settings.is_file() || !setup_folder.join("types/core.d.ts").is_file() {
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
    for line in text.lines() {
        match mistakes.last_mut() {
            // More about the mistake before it.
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
    if mistakes.is_empty() {
        let errors = String::from_utf8_lossy(&output.stderr);
        return TypeCheck::Skipped(format!(
            "TypeScript's checker failed: {}{}",
            text.trim(),
            errors.trim()
        ));
    }
    TypeCheck::Mistakes(mistakes)
}

/// These need Node, and the internet the first time.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{mod_finder::ModFinder, temporary_folder::TemporaryFolder};
    use gpui::TestAppContext;
    use std::path::PathBuf;

    fn get_typescript() -> PathBuf {
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("get-typescript.sh");
        let output = Command::new(script).output().unwrap();
        let errors = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{errors}");
        String::from_utf8(output.stdout).unwrap().trim().into()
    }

    /// A setup folder with the types that the browser writes.
    fn write_setup(cx: &mut TestAppContext) -> TemporaryFolder {
        let folder = TemporaryFolder::new();
        let types = crate::connect_boxes::types_for_mods(cx);
        ModFinder::new(folder.path().into(), folder.path().into())
            .write_types_for_editors(&types)
            .unwrap();
        folder
    }

    #[gpui::test]
    fn the_shipped_mods_and_the_examples_have_no_mistakes(cx: &mut TestAppContext) {
        let folder = write_setup(cx);
        for mods in ["mods", "examples/bookmarks-test/mods"] {
            let mods = Path::new(env!("CARGO_MANIFEST_DIR")).join(mods);
            let mut copy = Command::new("cp");
            copy.arg("-R").arg(mods).arg(folder.path());
            assert!(copy.status().unwrap().success());
        }
        for name in ["vertical-tabs", "bookmarks", "bookmarks-panel"] {
            let code = folder.path().join("mods").join(name).join("main.js");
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
        folder.write("mods/tabs/main.js", code);
        let TypeCheck::Mistakes(mistakes) = check_types(folder.path(), &get_typescript()) else {
            panic!("it was skipped");
        };
        let file = folder.path().join("mods/tabs/main.js");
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
