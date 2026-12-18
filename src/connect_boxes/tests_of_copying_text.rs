//! View mods that copy text, and that know where the setup folder is. What you can try by hand
//! is in the tests of the checklist.

use super::tests::*;
use gpui::{ClipboardItem, TestAppContext, VisualTestContext};
use std::time::Duration;

fn read_clipboard(cx: &mut VisualTestContext) -> Option<String> {
    cx.update(|_, cx| cx.read_from_clipboard()?.text())
}

#[gpui::test]
fn a_view_mod_copies_in_a_click_and_in_an_action_but_never_reads(cx: &mut TestAppContext) {
    // `init()` gets a `cx` that can be kept, which is how an action copies.
    let code = r#"import { View, div } from "gpui-kit";
export default class Mine extends View {
  actions = { copy: () => this.cx.write_to_clipboard("from an action") };
  init(props, cx) { this.cx = cx; }
  render() {
    return div().id("area").size_full()
      .on_click((event, cx) => cx.write_to_clipboard("it's “exact”\n  and has 2 lines"))
      .on_mouse_down("right", (event, cx) => console.log("read " + cx.read_from_clipboard()));
  }
}"#;
    let (setup, cx) = open(Some(code), cx);
    click_panel(100., cx);
    let copied = "it's “exact”\n  and has 2 lines";
    assert_eq!(read_clipboard(cx).as_deref(), Some(copied));
    let shortcuts =
        r#"{ "cmd-1": "vertical-tabs.copy", "cmd-t": null, "cmd-f": null, "cmd-shift-j": null }"#;
    setup
        .folder
        .write("setup/configs/test/shortcuts.json", shortcuts);
    wait_until_saves_are_noticed(cx);
    press_keys("cmd-1", cx);
    cx.run_until_parked();
    assert_eq!(read_clipboard(cx).as_deref(), Some("from an action"));
    assert_eq!(setup.ask_for_problems(cx).1, 0);

    cx.update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_string("a password".into())));
    right_click(bounds_of("panel vertical-tabs", cx).center(), cx);
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 1);
    assert!(text.contains("reading the clipboard"), "{text}");
    assert!(!text.contains("a password"), "{text}");
}

#[gpui::test]
fn the_copy_button_says_copied_until_a_moment_after_the_last_click(cx: &mut TestAppContext) {
    let code = r#"import { View, div } from "gpui-kit";
import { renderCopyButton } from "core/component-library";
export default class Mine extends View {
  render() {
    this.timesDrawn = (this.timesDrawn ?? 0) + 1;
    console.log(`drawn ${this.timesDrawn} times`);
    return div().size_full().child(renderCopyButton("copy", "some text", { label: "Copy" }).w(200).h(200));
  }
}"#;
    let (setup, cx) = open(Some(code), cx);
    let times_drawn = |cx: &mut VisualTestContext| {
        let (text, exit_code) = setup.ask_for_problems(cx);
        assert_eq!(exit_code, 0, "{text}");
        let counts = text.split("drawn ").skip(1);
        let counts = counts.filter_map(|rest| rest.split(' ').next()?.parse::<usize>().ok());
        counts.max().unwrap()
    };
    let wait = |milliseconds, cx: &mut VisualTestContext| {
        cx.executor()
            .advance_clock(Duration::from_millis(milliseconds));
        cx.run_until_parked();
    };
    let before = times_drawn(cx);
    click_panel(100., cx);
    assert_eq!(read_clipboard(cx).as_deref(), Some("some text"));
    let after_click = times_drawn(cx);
    assert!(after_click > before);
    wait(1000, cx);
    click_panel(100., cx);
    let after_second_click = times_drawn(cx);
    // The first click is over now, but not the second.
    wait(1000, cx);
    assert_eq!(times_drawn(cx), after_second_click);
    wait(600, cx);
    assert_eq!(times_drawn(cx), after_second_click + 1);
}

#[gpui::test]
fn a_view_mod_knows_the_setup_folder_and_can_show_it(cx: &mut TestAppContext) {
    let imports = r#"import { getSetupFolderPath } from "core/setup-folder";
import { showFileInFinder } from "core/downloads";"#;
    let code = test_mod(
        "this.path = getSetupFolderPath();",
        "report(this.path); showFileInFinder(getSetupFolderPath());",
    );
    let (setup, cx) = open(Some(&format!("{imports}\n{code}")), cx);
    let folder = setup.folder.path().join("setup");
    let reported = setup.click_and_get_report(cx);
    assert_eq!(reported.as_str(), folder.to_str());
    assert_eq!(*setup.shown_files.borrow(), [folder]);
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}
