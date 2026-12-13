//! What mods can ask for beyond tabs, and what they can't without your permission. Like
//! the tests beside this, these go all the way round.

use super::tests::*;
use crate::{notifications::Notification, temporary_folder::TemporaryFolder};
use gpui::{ClipboardItem, TestAppContext, VisualTestContext};

/// Opens a browser with one view mod of yours that needs this. `on_click` can use
/// `report`, and everything that is imported here.
fn open_with_needs<'a>(
    needs: &str,
    on_click: &str,
    cx: &'a mut TestAppContext,
) -> (Setup, &'a mut VisualTestContext) {
    let folder = TemporaryFolder::new();
    let code = format!(
        r#"import {{ findInPage, setPageZoom }} from "core/page";
import {{ readClipboard, writeClipboard }} from "core/clipboard";
import {{ showNotification }} from "core/notifications";
import {{ readFile, writeFile }} from "fs/promises";
{}"#,
        test_mod("", on_click)
    );
    write_mod_in(&folder, "vertical-tabs", &code);
    set_needs(&folder, "vertical-tabs", "view", needs);
    open_in(folder, cx)
}

fn set_needs(folder: &TemporaryFolder, name: &str, kind: &str, needs: &str) {
    let description =
        format!(r#"{{ "type": "{kind}", "entry": "main.js", "core": "1", "needs": [{needs}] }}"#);
    folder.write(&format!("setup/mods/{name}/mod.json"), &description);
}

fn click_answer(name: &'static str, cx: &mut VisualTestContext) {
    let button = bounds_of(name, cx);
    click(button.center(), cx);
    wait_a_second(cx);
}

fn is_asked(cx: &mut VisualTestContext) -> bool {
    cx.debug_bounds("permission-question").is_some()
}

#[gpui::test]
fn a_mod_can_search_and_zoom_a_page(cx: &mut TestAppContext) {
    let on_click = r#"const id = core.getOpenTabs()[0].id;
        setPageZoom(id, 1.5);
        findInPage(id, "here", { backwards: true }).then(async (found) =>
          report([found, await findInPage(id, "gone"), core.getOpenTabs()[0].zoom]));"#;
    let (setup, cx) = open_with_needs("", on_click, cx);
    assert_eq!(
        setup.click_and_get_report(cx),
        serde_json::json!([true, false, 1.5])
    );
    let calls = setup.web.calls(setup.web.open_tabs()[0]);
    assert_eq!(calls[1], "zoom 1.5");
    assert!(calls[2].contains("backwards: true"), "{calls:?}");
}

#[gpui::test]
fn a_zoom_that_makes_no_sense_is_refused(cx: &mut TestAppContext) {
    let on_click = "setPageZoom(core.getOpenTabs()[0].id, 150);";
    let (setup, cx) = open_with_needs("", on_click, cx);
    click_panel(100., cx);
    let (text, _) = setup.ask_for_problems(cx);
    assert!(
        text.contains("setPageZoom() takes a number from 0.25 to 5"),
        "{text}"
    );
}

#[gpui::test]
fn nothing_is_possible_without_permission(cx: &mut TestAppContext) {
    for (call, expected) in [
        ("readClipboard()", "Add \"clipboard:read\" to \"needs\""),
        (
            "writeClipboard('a')",
            "Add \"clipboard:write\" to \"needs\"",
        ),
        (
            "showNotification({ title: 'a' })",
            "Add \"notifications\" to \"needs\"",
        ),
        ("fetch('https://example.com/')", "example.com"),
        (
            "readFile('/etc/hosts', 'utf8')",
            "filesystem read is not granted",
        ),
    ] {
        let mut cx = cx.new_app();
        let on_click = format!(
            "(async () => {call})().then(() => report('done'), (error) => report(error.message));"
        );
        let (setup, cx) = open_with_needs("", &on_click, &mut cx);
        assert!(!is_asked(cx));
        let report = setup.click_and_get_report(cx);
        assert!(
            report.as_str().unwrap().contains(expected),
            "{call}: {report}"
        );
    }
}

#[gpui::test]
fn a_mod_gets_what_you_allow(cx: &mut TestAppContext) {
    let mut first = cx.new_app();
    first.write_to_clipboard(ClipboardItem::new_string("copied".into()));
    let on_click = r#"report(readClipboard());
        writeClipboard("from a mod");
        showNotification({ title: "Hello", text: "you" });"#;
    let needs = r#""clipboard:read", "clipboard:write", "notifications""#;
    let (setup, window) = open_with_needs(needs, on_click, &mut first);
    assert!(is_asked(window));
    let (text, exit_code) = setup.ask_for_problems(window);
    assert!(
        text.contains("vertical-tabs: read what you copied, replace what you"),
        "{text}"
    );
    assert_eq!(exit_code, 0);

    click_panel(200., window); // Nothing is allowed yet.
    assert!(setup.notifications.borrow().is_empty());
    click_answer("allow-permission", window);
    assert!(!is_asked(window));
    assert_eq!(setup.click_and_get_report(window), "copied");
    let now = window.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(now.as_deref(), Some("from a mod"));
    let shown = Notification {
        title: "Hello".into(),
        text: "you".into(),
    };
    assert_eq!(*setup.notifications.borrow(), [shown]);

    // It is remembered, until it needs more.
    let (setup, cx) = open_again(setup, cx);
    assert!(!is_asked(cx));
    set_needs(
        &setup.folder,
        "vertical-tabs",
        "view",
        r#""clipboard:read", "network:a.b""#,
    );
    wait_a_second(cx);
    assert!(is_asked(cx));
    click_answer("put-off-permission", cx);
    assert!(!is_asked(cx));
    let (text, _) = setup.ask_for_problems(cx);
    assert!(
        text.contains("vertical-tabs: exchange data with a.b"),
        "{text}"
    );
}

#[gpui::test]
fn files_can_be_used_only_in_the_folder_you_allow(cx: &mut TestAppContext) {
    let allowed = TemporaryFolder::new();
    let path = allowed.path().canonicalize().unwrap();
    let path = path.display();
    let on_click = format!(
        r#"(async () => {{
          await writeFile("{path}/note.txt", "hello");
          const text = await readFile("{path}/note.txt", "utf8");
          const readOutside = async () => readFile("{path}/../outside", "utf8");
          const outside = await readOutside().catch(() => "refused");
          report([text, outside]);
        }})().catch((error) => report(error.message));"#
    );
    let (setup, cx) = open_with_needs(&format!("\"files:{path}\""), &on_click, cx);
    click_answer("allow-permission", cx);
    click_panel(100., cx);
    // Files are read on another thread.
    for _ in 0..100 {
        std::thread::sleep(std::time::Duration::from_millis(5));
        cx.run_until_parked();
    }
    assert_eq!(
        setup.click_and_get_report(cx),
        serde_json::json!(["hello", "refused"])
    );
}

#[gpui::test]
fn a_shipped_mod_needs_no_permission_but_your_copy_does(cx: &mut TestAppContext) {
    let folder = TemporaryFolder::new();
    let code = std::fs::read_to_string("mods/history/main.js").unwrap();
    write_mod_of_kind(&folder, "data", "history", &code);
    set_needs(&folder, "history", "data", r#""notifications""#);
    let (setup, cx) = open_in(folder, cx);
    assert!(is_asked(cx));
    std::fs::remove_dir_all(setup.folder.path().join("setup/mods/history")).unwrap();
    wait_a_second(cx);
    assert!(!is_asked(cx));
}

/// Opens the setup in `examples/what-mods-can-ask-for`.
fn open_examples(cx: &mut TestAppContext) -> (Setup, &mut VisualTestContext) {
    let folder = TemporaryFolder::new();
    copy_folder(
        std::path::Path::new("examples/what-mods-can-ask-for"),
        &folder.path().join("setup"),
    );
    open_in(folder, cx)
}

fn copy_folder(from: &std::path::Path, to: &std::path::Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let to = to.join(entry.file_name());
        match entry.file_type().unwrap().is_dir() {
            true => copy_folder(&entry.path(), &to),
            false => drop(std::fs::copy(entry.path(), to).unwrap()),
        }
    }
}

const LAYOUT_WITH_PANELS: &str = r#"{ "row": [
    { "mod": "vertical-tabs", "size": 240, "max": 400 },
    { "column": [{ "mod": "notes", "size": 100 }], "size": 100, "hidden": true },
    { "mod": "notes", "id": "above", "floating": { "width": 200, "height": 100 }, "hidden": true },
    { "pages": true }
] }"#;

fn open_with_panels<'a>(
    on_click: &str,
    cx: &'a mut TestAppContext,
) -> (Setup, &'a mut VisualTestContext) {
    let code = format!(
        "import {{ getPanels, hidePanel, resizePanel, showPanel }} from \"core/panels\";\n{}",
        test_mod("", on_click)
    );
    let notes = r#"import { View } from "gpui-kit";
import { Input, InputState } from "gpui-base";
export default class Notes extends View {
  init() { this.field = InputState.new({}); }
  render() { return Input.new(this.field); }
}"#;
    let mods = [("vertical-tabs", code.as_str()), ("notes", notes)];
    open_with(Some(LAYOUT_WITH_PANELS), &mods, cx)
}

#[gpui::test]
fn mods_know_the_panels(cx: &mut TestAppContext) {
    let (setup, cx) = open_with_panels("report(getPanels());", cx);
    let expected = serde_json::json!([
        { "id": "vertical-tabs", "mod": "vertical-tabs", "isShown": true, "isFloating": false, "size": 240 },
        { "id": "notes", "mod": "notes", "isShown": false, "isFloating": false, "size": 100 },
        { "id": "above", "mod": "notes", "isShown": false, "isFloating": true },
    ]);
    assert_eq!(setup.click_and_get_report(cx), expected);
}

#[gpui::test]
fn mods_can_show_hide_and_resize_panels(cx: &mut TestAppContext) {
    let on_click = r#"const isShown = getPanels().find(({ id }) => id === "notes").isShown;
        isShown ? hidePanel("notes") : showPanel("notes");
        resizePanel("vertical-tabs", isShown ? 300 : 9999);"#;
    let (_setup, cx) = open_with_panels(on_click, cx);
    let page_before = bounds_of("pages", cx);
    assert!(cx.debug_bounds("panel notes").is_none());
    click_panel(100., cx);
    assert_eq!(bounds_of("panel notes", cx).size.width, gpui::px(100.));
    assert_eq!(
        bounds_of("panel vertical-tabs", cx).size.width,
        gpui::px(400.)
    );
    click_panel(100., cx);
    assert_eq!(
        bounds_of("panel vertical-tabs", cx).size.width,
        gpui::px(300.)
    );
    let page = bounds_of("pages", cx);
    assert_eq!(page.size.width, page_before.size.width - gpui::px(60.));
}

#[gpui::test]
fn a_floating_panel_is_over_the_page_and_can_have_the_keyboard(cx: &mut TestAppContext) {
    let on_click = r#"const { isShown } = getPanels().find(({ id }) => id === "above");
        isShown ? hidePanel("above") : showPanel("above", { focus: true });"#;
    let (_setup, cx) = open_with_panels(on_click, cx);
    let page = bounds_of("pages", cx);
    let page_focus = cx.update(|window, cx| window.focused(cx));
    click_panel(100., cx);
    assert_eq!(bounds_of("pages", cx), page);
    let panel = bounds_of("panel above", cx);
    assert!(page.intersects(&panel));
    let in_field = cx.update(|window, cx| window.focused(cx));
    assert_ne!(in_field, page_focus);
    cx.simulate_input("typed"); // Nothing else has it.
    assert_eq!(cx.update(|window, cx| window.focused(cx)), in_field);

    click_panel(100., cx);
    assert!(cx.debug_bounds("panel above").is_none());
    cx.run_until_parked();
    assert_eq!(cx.update(|window, cx| window.focused(cx)), page_focus);
}

#[gpui::test]
fn a_panel_that_does_not_exist_is_a_problem(cx: &mut TestAppContext) {
    let (setup, cx) = open_with_panels("showPanel('sidebar');", cx);
    click_panel(100., cx);
    let (text, _) = setup.ask_for_problems(cx);
    assert!(
        text.contains("layout.json has no panel \"sidebar\". It has: vertical-tabs, notes, above"),
        "{text}"
    );
}

#[gpui::test]
fn the_example_palette_finds_and_runs_commands(cx: &mut TestAppContext) {
    let (setup, cx) = open_examples(cx);
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 0, "{text}");
    let toolbar = bounds_of("panel toolbar", cx);
    let button = gpui::point(gpui::px(320.), gpui::px(22.));
    let button = toolbar.origin + button;
    click(button, cx);
    assert!(cx.debug_bounds("panel command-palette").is_some());
    cx.simulate_input("hide tab");
    cx.simulate_keystrokes("enter");
    assert!(cx.debug_bounds("panel command-palette").is_none());
    assert!(cx.debug_bounds("panel vertical-tabs").is_none());

    let toolbar = bounds_of("panel toolbar", cx);
    click(
        toolbar.origin + gpui::point(gpui::px(320.), gpui::px(22.)),
        cx,
    );
    cx.simulate_input("find in");
    cx.simulate_keystrokes("enter");
    assert!(cx.debug_bounds("panel page-search").is_some());
    cx.simulate_input("here");
    cx.simulate_keystrokes("enter");
    let calls = setup.web.calls(setup.web.open_tabs()[0]);
    assert!(calls.last().unwrap().starts_with("find"), "{calls:?}");
    cx.simulate_keystrokes("escape");
    assert!(cx.debug_bounds("panel page-search").is_none());
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 0, "{text}");
}

fn open_with_data_mod<'a>(
    code: &str,
    cx: &'a mut TestAppContext,
) -> (Setup, &'a mut VisualTestContext) {
    let folder = TemporaryFolder::new();
    let code = format!(
        r#"import {{ runActionLater }} from "core/data";
import {{ getOpenTabs, openTab }} from "core/tabs";
export default {{ {code} }};"#
    );
    write_mod_of_kind(&folder, "data", "worker", &code);
    open_in(folder, cx)
}

fn let_time_pass(seconds: u64, cx: &mut VisualTestContext) {
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(seconds));
    cx.run_until_parked();
}

#[gpui::test]
fn an_action_can_run_later_and_again_and_again(cx: &mut TestAppContext) {
    let code = r#"actions: {
        work({ step }) {
          runActionLater(60_000, "work", { step: step + 1 });
          openTab(`https://work.example/${step}`, { show: false });
        },
      },
      events: { "browser.onStart"() {
        // The second only moves the first.
        runActionLater(60_000, "work", { step: 0 });
        runActionLater(90_000, "work", { step: 0 });
      } }"#;
    let (setup, cx) = open_with_data_mod(code, cx);
    let before = setup.web.open_tabs().len();
    let_time_pass(70, cx);
    assert_eq!(setup.web.open_tabs().len(), before);
    // Many more than one chain of events may have.
    for step in 1..=30 {
        let_time_pass(if step == 1 { 21 } else { 61 }, cx);
        assert_eq!(setup.web.open_tabs().len(), before + step);
    }
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 0, "{text}");
}

#[gpui::test]
fn a_mod_that_repeats_something_too_fast_is_stopped(cx: &mut TestAppContext) {
    let code = r#"actions: { work() { runActionLater(100, "work"); } },
      events: { "browser.onStart"() { runActionLater(100, "work"); } }"#;
    let (setup, cx) = open_with_data_mod(code, cx);
    for _ in 0..30 {
        let_time_pass(1, cx);
    }
    let (text, _) = setup.ask_for_problems(cx);
    assert!(text.contains("again and again"), "{text}");
}

#[gpui::test]
fn only_your_own_actions_can_run_later(cx: &mut TestAppContext) {
    let code =
        r#"events: { "browser.onStart"() { runActionLater(1, "wrok"); } }, actions: { work() {} }"#;
    let (setup, cx) = open_with_data_mod(code, cx);
    let (text, _) = setup.ask_for_problems(cx);
    assert!(
        text.contains("has no action \"wrok\". It has: work"),
        "{text}"
    );
}

fn items_in_menu_of_mods(cx: &mut VisualTestContext) -> Vec<(String, Box<dyn gpui::Action>)> {
    let menus = cx.update(|_, cx| cx.get_menus()).unwrap();
    let items = menus.into_iter().filter(|menu| menu.name == "Mods");
    let items = items.flat_map(|menu| menu.items);
    let items = items.filter_map(|item| match item {
        gpui::OwnedMenuItem::Action { name, action, .. } => Some((name, action)),
        _ => None,
    });
    items.collect()
}

#[gpui::test]
fn mods_add_to_the_menu_bar(cx: &mut TestAppContext) {
    let code = r#"actions: { work() { openTab("https://menu.example/"); } }, menuItems: { "Do It": "work" }"#;
    let (setup, cx) = open_with_data_mod(code, cx);
    let before = setup.web.open_tabs().len();
    let (name, action) = items_in_menu_of_mods(cx).remove(0);
    assert_eq!(name, "Do It");
    cx.update(|window, cx| window.dispatch_action(action, cx));
    cx.run_until_parked();
    assert_eq!(setup.web.open_tabs().len(), before + 1);

    let code = r#"export default { actions: { work() {} }, menuItems: { "Do It": "wrok" } };"#;
    setup.folder.write("setup/mods/worker/main.js", code);
    wait_a_second(cx);
    let (text, _) = setup.ask_for_problems(cx);
    assert!(
        text.contains("runs \"wrok\", which isn't one of the actions"),
        "{text}"
    );

    std::fs::remove_dir_all(setup.folder.path().join("setup/mods/worker")).unwrap();
    wait_a_second(cx);
    assert!(items_in_menu_of_mods(cx).is_empty());
}

#[gpui::test]
fn the_example_reminder_shows_a_notification(cx: &mut TestAppContext) {
    let folder = TemporaryFolder::new();
    copy_folder(
        std::path::Path::new("examples/what-mods-can-ask-for/mods/reminders"),
        &folder.path().join("setup/mods/reminders"),
    );
    let (setup, cx) = open_in(folder, cx);
    click_answer("allow-permission", cx);
    let (_, action) = items_in_menu_of_mods(cx).remove(0);
    cx.update(|window, cx| window.dispatch_action(action, cx));
    let_time_pass(599, cx);
    assert!(setup.notifications.borrow().is_empty());
    let_time_pass(2, cx);
    assert_eq!(setup.notifications.borrow()[0].title, "Reminder");
}

#[gpui::test]
fn a_mod_can_fetch_from_the_website_you_allow(cx: &mut TestAppContext) {
    use std::io::{Read as _, Write as _};
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = server.local_addr().unwrap();
    std::thread::spawn(move || {
        for stream in server.incoming() {
            let mut stream = stream.unwrap();
            assert!(stream.read(&mut [0; 4096]).unwrap() > 0);
            let answer =
                "HTTP/1.1 200 OK\r\nContent-Length: 12\r\nConnection: close\r\n\r\n{\"found\": 7}";
            stream.write_all(answer.as_bytes()).unwrap();
        }
    });
    let on_click = format!(
        r#"(async () => (await (await fetch("http://{address}/")).json()).found)()
          .then(report, (error) => report(error.message));"#
    );
    let (setup, cx) = open_with_needs(r#""network:127.0.0.1""#, &on_click, cx);
    click_answer("allow-permission", cx);
    click_panel(100., cx);
    for _ in 0..200 {
        std::thread::sleep(std::time::Duration::from_millis(5));
        cx.run_until_parked();
    }
    assert_eq!(setup.click_and_get_report(cx), 7);
}

#[gpui::test]
fn a_mod_can_make_the_folder_that_you_allow(cx: &mut TestAppContext) {
    let parent = TemporaryFolder::new();
    let folder = parent.path().canonicalize().unwrap().join("new/folder");
    let path = folder.display();
    let on_click = format!(
        r#"(async () => {{
          const {{ mkdir }} = await import("fs/promises");
          await mkdir("{path}", {{ recursive: true }});
          await writeFile("{path}/note.txt", "hello");
        }})().then(() => report("done"), (error) => report(error.message));"#
    );
    let (setup, cx) = open_with_needs(&format!("\"files:{path}\""), &on_click, cx);
    click_answer("allow-permission", cx);
    click_panel(100., cx);
    for _ in 0..100 {
        std::thread::sleep(std::time::Duration::from_millis(5));
        cx.run_until_parked();
    }
    assert_eq!(setup.click_and_get_report(cx), "done");
    assert!(folder.join("note.txt").is_file());
}

// Step 8 of docs/12-hooks-plan.md: things that people ask for. The others are example mods.

#[gpui::test]
fn a_mod_can_keep_at_most_20_tabs(cx: &mut TestAppContext) {
    let code = r#"import { closeTab, getOpenTabs, openTab } from "core/tabs";
/** @satisfies {import("core/data").DataMod} */
const dataMod = {
  actions: { openMany() { for (let i = 0; i < 30; i++) openTab("https://many.example/"); } },
  menuItems: { "Open Many": "openMany" },
  events: {
    "tab.onOpen"({ tab }) {
      const tooMany = getOpenTabs().length - 20;
      const others = getOpenTabs().filter(({ id }) => id !== tab.id);
      others.sort((a, b) => (a.lastViewedAt ?? a.openedAt) - (b.lastViewedAt ?? b.openedAt));
      for (const { id } of others.slice(0, Math.max(0, tooMany))) closeTab(id);
    },
  },
};
export default dataMod;"#;
    let folder = TemporaryFolder::new();
    write_mod_of_kind(&folder, "data", "at-most-20", code);
    let (setup, cx) = open_in(folder, cx);
    let (_, action) = items_in_menu_of_mods(cx).remove(0);
    cx.update(|window, cx| window.dispatch_action(action, cx));
    wait_a_second(cx);
    assert_eq!(setup.web.open_tabs().len(), 20);
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 0, "{text}");
}

#[gpui::test]
fn a_mod_can_open_links_to_other_websites_in_the_background(cx: &mut TestAppContext) {
    let code = r#"import { getOpenTabs } from "core/tabs";
const findHost = (url) => /^https?:\/\/([^/?#]+)/.exec(url)?.[1];
export default {
  decisions: {
    "link.onPressDecision"({ tabId, url }) {
      const from = getOpenTabs().find(({ id }) => id === tabId);
      if (from && findHost(from.url) !== findHost(url)) return { where: "backgroundTab", url };
    },
  },
};"#;
    let folder = TemporaryFolder::new();
    write_mod_of_kind(&folder, "data", "other-websites", code);
    let (setup, cx) = open_in(folder, cx);
    let tab = setup.web.open_tabs()[0];
    for (url, expected) in [("https://example.com/b", 1), ("https://other.example/", 2)] {
        let press = crate::browser::LinkPress {
            url: url.into(),
            modifiers: gpui::Modifiers::default(),
            mouse_button: Some(gpui::MouseButton::Left),
            wants_new_tab: false,
        };
        setup.web.press_link(tab, press, cx);
        assert_eq!(setup.web.open_tabs().len(), expected, "{url}");
    }
    assert_eq!(setup.find_shown_tab(cx), Some(tab));
}

#[gpui::test]
fn a_mod_can_show_how_long_pages_took(cx: &mut TestAppContext) {
    let times = r#"import { getAllItems, saveItem } from "core/data";
export default {
  queries: { list: () => getAllItems() },
  events: { "page.onLoad": async ({ url, milliseconds }) => { await saveItem({ url, milliseconds }); } },
};"#;
    let folder = TemporaryFolder::new();
    write_mod_of_kind(&folder, "data", "load-times", times);
    let view = format!(
        "import {{ readFromDataMod }} from \"core/data\";\n{}",
        test_mod(
            r#"this.times = readFromDataMod("load-times", "list").data;"#,
            "report(this.times.map(({ milliseconds }) => milliseconds));",
        )
    );
    write_mod_in(&folder, "vertical-tabs", &view);
    let (setup, cx) = open_in(folder, cx);
    let loaded = crate::browser::PageEvent::Loaded {
        tab: setup.web.open_tabs()[0],
        url: "https://example.com/".into(),
        took: std::time::Duration::from_millis(250),
    };
    setup.web.send(loaded, cx);
    assert_eq!(setup.click_and_get_report(cx), serde_json::json!([250]));
}
