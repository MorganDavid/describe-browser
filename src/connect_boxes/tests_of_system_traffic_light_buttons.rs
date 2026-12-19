//! The red, yellow and green buttons of macOS go where a mod drew `SystemTrafficLightButtons`,
//! from the component, through the mod runtime, to the layout.

use super::{tests::*, tests_of_test_config::watch_for};
use crate::temporary_folder::TemporaryFolder;
use gpui::{TestAppContext, VisualTestContext, point, px};

/// The buttons are 13 pixels from its left and 15 from its top. It says when its code runs.
const SIDEBAR: &str = r#"import { View, div } from "gpui-kit";
import { SystemTrafficLightButtons } from "core/ui";
export default class TestMod extends View {
  render() {
    console.log("ran");
    return div().size_full()
      .child(div().flex().pl(13).pt(15).child(SystemTrafficLightButtons.new()));
  }
}"#;

/// Has the buttons only while nothing is at its left, 20 pixels from its left.
const BAR_THAT_TAKES_THEM_IN_THE_CORNER: &str = r#"import { View, div } from "gpui-kit";
import { SystemTrafficLightButtons } from "core/ui";
import { getPanelPosition } from "core/panel";
export default class TestMod extends View {
  render() {
    const position = getPanelPosition();
    const isInCorner = position?.type === "docked" && position.left === null;
    return div().size_full().flex().pl(20).pt(15)
      .child(isInCorner ? SystemTrafficLightButtons.new() : div());
  }
}"#;

/// Has them in a box that is too small to show them, as if scrolled out of sight.
const BAR_WITH_THEM_OUT_OF_SIGHT: &str = r#"import { View, div } from "gpui-kit";
import { SystemTrafficLightButtons } from "core/ui";
export default class TestMod extends View {
  render() {
    return div().size_full().flex().pl(20).pt(15)
      .child(div().h(0).overflow_hidden().child(SystemTrafficLightButtons.new()));
  }
}"#;

fn take_what_the_sidebar_said(setup: &Setup) -> Vec<String> {
    let said = setup.take_problems().into_iter();
    said.filter_map(|said| Some(said.strip_prefix("vertical-tabs info: ")?.to_string()))
        .collect()
}

fn show_or_hide_sidebar(cx: &mut VisualTestContext) {
    press_keys("cmd-s", cx);
    assert!(!watch_for(600, cx), "it still moves");
}

#[gpui::test]
fn the_buttons_go_to_the_first_panel_on_screen_that_has_them(cx: &mut TestAppContext) {
    let mods = [
        ("vertical-tabs", SIDEBAR),
        ("address-bar", BAR_THAT_TAKES_THEM_IN_THE_CORNER),
    ];
    let (setup, cx) = open_with(None, &mods, cx);
    let in_sidebar = Some(point(px(13.), px(15.)));
    let in_bar = Some(point(px(20.), px(15.)));
    assert_eq!(find_system_traffic_light_buttons(cx), in_sidebar);
    assert!(take_what_the_sidebar_said(&setup).contains(&"ran".into()));

    // The sidebar is drawn from what GPUI kept, and the buttons stay.
    let tab = setup.web.open_tabs()[0];
    setup.web.set_title(tab, "Another title", cx);
    watch_for(100, cx);
    assert_eq!(find_system_traffic_light_buttons(cx), in_sidebar);

    show_or_hide_sidebar(cx);
    assert_eq!(find_system_traffic_light_buttons(cx), in_bar);
    show_or_hide_sidebar(cx);
    assert_eq!(find_system_traffic_light_buttons(cx), in_sidebar);
    assert!(take_what_the_sidebar_said(&setup).is_empty());
}

#[gpui::test]
fn the_buttons_follow_a_sliding_panel_and_hide_without_one(cx: &mut TestAppContext) {
    let mods = [
        ("vertical-tabs", SIDEBAR),
        ("address-bar", BAR_WITH_THEM_OUT_OF_SIGHT),
    ];
    let (setup, cx) = open_with(None, &mods, cx);
    let in_sidebar = Some(point(px(13.), px(15.)));
    assert_eq!(find_system_traffic_light_buttons(cx), in_sidebar);
    take_what_the_sidebar_said(&setup);

    // Once all three are outside the window, they are hidden.
    press_keys("cmd-s", cx);
    watch_for(32, cx);
    let sliding = find_system_traffic_light_buttons(cx).expect("they are on the sliding panel");
    assert!(sliding.x < px(13.) && sliding.y == px(15.), "{sliding:?}");
    assert!(!watch_for(600, cx), "it still moves");
    assert_eq!(find_system_traffic_light_buttons(cx), None);

    show_or_hide_sidebar(cx);
    assert_eq!(find_system_traffic_light_buttons(cx), in_sidebar);
    assert!(take_what_the_sidebar_said(&setup).is_empty());
}

/// macOS shows its own buttons at the top of the screen then, so the space is gone, and the
/// mod draws again by itself. A mod without a frame is drawn without GPUI's cache: that works too.
#[gpui::test]
fn in_full_screen_the_buttons_take_no_space(cx: &mut TestAppContext) {
    const BAR: &str = r#"import { View, div } from "gpui-kit";
import { getTheme } from "core/theme";
import { Image, SystemTrafficLightButtons } from "core/ui";
export default class Bar extends View {
  render() {
    return div().flex().size(100).bg(getTheme().background)
      .child(SystemTrafficLightButtons.new())
      .child(Image.new("marker.svg").size(16));
  }
}"#;
    let layout = r#"{ "row": [{ "pages": true }],
        "floating": [{ "mod": "bar", "position": "topLeft", "frameless": true }] }"#;
    let folder = TemporaryFolder::new();
    folder.write("setup/configs/test/layout.json", layout);
    let shortcuts = CMD_N_OPENS_A_TAB.replace("{", r#"{ "cmd-b": "bar.openFloatingPanel","#);
    folder.write("setup/configs/test/shortcuts.json", &shortcuts);
    write_mod_in(&folder, "bar", BAR);
    let marker = r#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"/>"#;
    folder.write("setup/configs/test/images/marker.svg", marker);
    let (setup, cx) = open_in(folder, cx);
    press_keys("cmd-b", cx);
    let marker = |cx: &mut VisualTestContext| {
        let marker = cx.debug_bounds("image marker.svg").unwrap();
        marker.left() - bounds_of("panel floating bar", cx).left()
    };
    let in_bar = |cx: &mut VisualTestContext| Some(bounds_of("panel floating bar", cx).origin);
    assert_eq!(marker(cx), px(60.));
    assert_eq!(find_system_traffic_light_buttons(cx), in_bar(cx));
    let toggle_full_screen = |cx: &mut VisualTestContext| {
        cx.update(|window, _| {
            window.toggle_fullscreen();
            window.refresh();
        });
        watch_for(100, cx);
    };
    toggle_full_screen(cx);
    assert_eq!(marker(cx), px(0.));
    assert_eq!(find_system_traffic_light_buttons(cx), None);
    toggle_full_screen(cx);
    assert_eq!(marker(cx), px(60.));
    assert_eq!(find_system_traffic_light_buttons(cx), in_bar(cx));
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

/// `check` reads the code of the view mods of the config. Without one that places the buttons,
/// the window has none, and that is an error.
#[gpui::test]
fn check_says_when_no_mod_places_the_buttons(cx: &mut TestAppContext) {
    let layout =
        r#"{ "row": [{ "mod": "side", "size": 200, "hidden": true }, { "pages": true }] }"#;
    let without = r#"import { View, div } from "gpui-kit";
export default class Side extends View { render() { return div(); } }"#;
    let mods = [
        ("side", without),
        ("vertical-tabs", without),
        ("address-bar", without),
    ];
    let (setup, cx) = open_with(Some(layout), &mods, cx);
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 1, "{text}");
    assert!(text.contains("the window has no buttons to close, minimize and zoom it"));
    assert!(text.contains("SystemTrafficLightButtons.new()"));
    assert_eq!(find_system_traffic_light_buttons(cx), None);

    // A hidden panel counts, because its code has them.
    setup
        .folder
        .write("setup/configs/test/mods/side/main.js", SIDEBAR);
    watch_for(1000, cx);
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 0, "{text}");
}
