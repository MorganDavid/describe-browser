//! Secrets of mods, such as tokens, with a fake that stands in for the Keychain. What matters
//! most is that a secret goes nowhere else.

use super::tests::*;
use crate::{secrets_of_mods::NameOfSecret, temporary_folder::TemporaryFolder};
use gpui::{TestAppContext, VisualTestContext};

/// In every value that these tests save, so that it can be looked for.
const PART_OF_EVERY_SECRET: &str = "hunter2";

/// A view mod that tries these when it is clicked, and says each result or error.
fn write_view_that_tries(folder: &TemporaryFolder, name: &str, permissions: &str, tries: &[&str]) {
    let tries: Vec<_> = tries
        .iter()
        .map(|code| {
            format!(
                "try {{ console.log(JSON.stringify(await {code})); }} \
                 catch (error) {{ console.log(error.message); }}"
            )
        })
        .collect();
    let on_click = format!("(async () => {{ {} }})();", tries.join("\n"));
    let code = format!("{IMPORTS}{}", test_mod("", &on_click));
    write_mod_in(folder, name, &code);
    write_permissions(folder, name, "view", permissions);
}

const IMPORTS: &str = "import { deleteSecret, getSecret, saveSecret } from \"core/secrets\";\n";

fn write_permissions(folder: &TemporaryFolder, name: &str, kind: &str, permissions: &str) {
    folder.write(
        &format!("setup/configs/test/mods/{name}/mod.json"),
        &format!(
            r#"{{ "type": "{kind}", "entry": "main.js", "core": "1", "permissions": {permissions} }}"#
        ),
    );
}

fn click_and_take_said(setup: &Setup, cx: &mut VisualTestContext) -> Vec<String> {
    setup.take_problems();
    click_panel(100., cx);
    wait_until_saves_are_noticed(cx);
    let said = setup.take_problems().into_iter();
    said.filter_map(|said| Some(said.strip_prefix("vertical-tabs info: ")?.to_string()))
        .collect()
}

fn name_secret(mod_id: &str, name: &str) -> NameOfSecret {
    NameOfSecret {
        mod_id: mod_id.into(),
        name: name.into(),
    }
}

#[gpui::test]
fn a_mod_reads_back_what_it_saved(cx: &mut TestAppContext) {
    let folder = TemporaryFolder::new();
    write_view_that_tries(
        &folder,
        "vertical-tabs",
        r#"["secrets"]"#,
        &[
            "getSecret('token')",
            "saveSecret('token', 'hunter2')",
            "getSecret('token')",
            "saveSecret('token', 'hunter2 again')",
            "getSecret('token')",
            "getSecret('other')",
            "deleteSecret('token')",
            "deleteSecret('token')",
            "getSecret('token')",
            "saveSecret('kept', 'hunter2 kept')",
        ],
    );
    let (setup, cx) = open_in(folder, cx);
    let said = click_and_take_said(&setup, cx);
    // What only does something answers nothing.
    let expected = [
        "null",
        "null",
        "\"hunter2\"",
        "null",
        "\"hunter2 again\"",
        "null",
        "null",
        "null",
        "null",
        "null",
    ];
    assert_eq!(said, expected);
    let kept = (name_secret("vertical-tabs", "kept"), "hunter2 kept".into());
    assert_eq!(setup.secrets_of_mods.list_secrets_of_fake(), [kept]);
}

/// They are by the mod's name, so nothing that a mod gives as a name reaches another's.
#[gpui::test]
fn a_mod_can_not_read_the_secret_of_another(cx: &mut TestAppContext) {
    let folder = TemporaryFolder::new();
    write_view_that_tries(
        &folder,
        "vertical-tabs",
        r#"["secrets"]"#,
        &[
            "getSecret('token')",
            "getSecret('other-mod/token')",
            "getSecret('../other-mod/token')",
            "deleteSecret('token')",
        ],
    );
    let (setup, cx) = open_in(folder, cx);
    let of_other = name_secret("other-mod", "token");
    drop(
        setup
            .secrets_of_mods
            .save(of_other.clone(), "hunter2".into()),
    );
    assert_eq!(click_and_take_said(&setup, cx), ["null"; 4]);
    let kept = setup.secrets_of_mods.list_secrets_of_fake();
    assert_eq!(kept, [(of_other, "hunter2".into())]);
}

#[gpui::test]
fn each_function_needs_the_permission(cx: &mut TestAppContext) {
    let folder = TemporaryFolder::new();
    let tries = [
        "saveSecret('token', 'hunter2')",
        "getSecret('token')",
        "deleteSecret('token')",
    ];
    write_view_that_tries(&folder, "vertical-tabs", "[]", &tries);
    let (setup, cx) = open_in(folder, cx);
    let expected = ["saveSecret", "getSecret", "deleteSecret"].map(|function| {
        format!(
            r#"`core/secrets.{function}`: {function}() needs "secrets" in "permissions" of this mod's mod.json"#
        )
    });
    assert_eq!(click_and_take_said(&setup, cx), expected);
    assert!(setup.secrets_of_mods.list_secrets_of_fake().is_empty());
}

/// Whatever goes wrong, also when a mod gives the secret where the name belongs.
#[gpui::test]
fn no_error_has_the_secret_in_it(cx: &mut TestAppContext) {
    let folder = TemporaryFolder::new();
    let tries = [
        "saveSecret('hunter2\\n', 'token')",
        "saveSecret('hunter2'.repeat(100), 'token')",
        "getSecret('hunter2'.repeat(100))",
        "saveSecret('', 'hunter2')",
        "saveSecret('hunter2')",
        "saveSecret('token', { secret: 'hunter2' })",
        "saveSecret('token', '')",
        "saveSecret('token', 'hunter2' + 'a'.repeat(16 * 1024 - 6))",
        // As long as one can be, but the Keychain refuses.
        "saveSecret('token', 'hunter2' + 'a'.repeat(16 * 1024 - 7))",
        "getSecret('token')",
        "deleteSecret('token')",
    ];
    write_view_that_tries(&folder, "vertical-tabs", r#"["secrets"]"#, &tries);
    let (setup, cx) = open_in(folder, cx);
    setup.secrets_of_mods.fail_everything_from_now_on();
    setup.take_problems();
    click_panel(100., cx);
    wait_until_saves_are_noticed(cx);
    let everything_said = setup.take_problems().join("\n");
    for expected in [
        "needs the secret's name first",
        "needs the secret as text after its name, but got nothing",
        "needs the secret as text after its name, but got an object",
        "without any text",
        "at most 16 KB, but got 16385 bytes",
        "saveSecret() failed: The user name or passphrase",
        "getSecret() failed: The user name or passphrase",
        "deleteSecret() failed: The user name or passphrase",
    ] {
        assert!(
            everything_said.contains(expected),
            "{expected}: {everything_said}"
        );
    }
    let (report, _) = setup.ask_for_problems(cx);
    for text in [&everything_said, &report] {
        assert!(!text.contains(PART_OF_EVERY_SECRET), "{text}");
    }
}

#[gpui::test]
fn secrets_are_refused_while_drawing(cx: &mut TestAppContext) {
    let folder = TemporaryFolder::new();
    let render = "if (!this.tried) { this.tried = true; \
                  getSecret('token').catch((error) => console.log(error.message)); }";
    let code = format!("{IMPORTS}{}", test_mod(render, ""));
    write_mod_in(&folder, "vertical-tabs", &code);
    write_permissions(&folder, "vertical-tabs", "view", r#"["secrets"]"#);
    let (setup, cx) = open_in(folder, cx);
    wait_until_saves_are_noticed(cx);
    let said = setup.take_problems().join("\n");
    assert!(
        said.contains("getSecret() can't be used while drawing"),
        "{said}"
    );
}

/// A view gives it what the user typed. The data mod keeps it, and uses it in its actions.
#[gpui::test]
fn a_data_mod_keeps_a_secret_in_an_action_and_not_in_a_query(cx: &mut TestAppContext) {
    let folder = TemporaryFolder::new();
    let data_mod = format!(
        "{IMPORTS}
export default {{
  queries: {{ readToken: () => getSecret('token') }},
  actions: {{
    connect: async ({{ token }}) => {{ await saveSecret('token', token); }},
    countLetters: async () => (await getSecret('token')).length,
  }},
}};"
    );
    write_mod_of_kind(&folder, "data", "keeper", &data_mod);
    write_permissions(&folder, "keeper", "data", r#"["secrets"]"#);
    let on_click = "(async () => {
      await runAction('keeper.connect', { token: 'hunter2' });
      console.log(await runAction('keeper.countLetters'));
    })();";
    let render = "readFromDataMod('keeper', 'readToken');";
    let code = format!(
        "import {{ runAction }} from \"core/actions\";\n\
         import {{ readFromDataMod }} from \"core/data\";\n{}",
        test_mod(render, on_click)
    );
    write_mod_in(&folder, "vertical-tabs", &code);
    let (setup, cx) = open_in(folder, cx);
    wait_until_saves_are_noticed(cx);
    let (report, _) = setup.ask_for_problems(cx);
    assert!(
        report.contains("getSecret() can't be used in a query"),
        "{report}"
    );
    assert_eq!(click_and_take_said(&setup, cx), ["7"]);
    let kept = (name_secret("keeper", "token"), "hunter2".into());
    assert_eq!(setup.secrets_of_mods.list_secrets_of_fake(), [kept]);
    let (report, _) = setup.ask_for_problems(cx);
    assert!(!report.contains(PART_OF_EVERY_SECRET), "{report}");
}
