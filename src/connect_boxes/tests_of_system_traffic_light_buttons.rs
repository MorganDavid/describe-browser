//! The red, yellow and green buttons of macOS go where a mod drew `SystemTrafficLightButtons`,
//! from the component, through the mod runtime, to the layout.

use super::{
    tests::*,
    tests_of_test_config::watch_for,
};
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
