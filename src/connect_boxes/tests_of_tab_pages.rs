//! `TabPage` and the tab in front: a mod draws another tab's page over the shown one, as a
//! glance does, and shortcuts act on that tab, also Cmd+Shift+C, which copies its address.
//! Only the web engine is faked.

use super::{tests::*, tests_of_floating_panels::choose_menu_item};
use crate::tabs::TabId;
use gpui::{TestAppContext, VisualTestContext, px};

/// Its action `glance` opens a tab in the background, puts it in front, and draws its page in
/// a box of 300 × 200 in the middle of the page area. Says which tab is in front each time it
/// draws, and how round the page area is. The fake web engine gives every page the same
/// address, so it says the `id`. It asks for round corners, which it doesn't get, and `show`
/// shows its tab.
const GLANCER: &str = r#"import { View, div } from "gpui-kit";
import { getTabInFront, openTab, putTabInFront, showTab } from "core/tabs";
import { getTheme } from "core/theme";
import { getCornerRadiusOfPages } from "core/window";
import { TabPage } from "core/ui";
export default class Glancer extends View {
  actions = {
    glance: () => {
      this.tabId = openTab("https://glanced.example/", { show: false });
      putTabInFront(this.tabId);
    },
    show: () => showTab(this.tabId),
  };
  init(props, cx) {
    this.cx = cx;
    this.tabId = null;
  }
  render() {
    console.log(`corners of pages: ${getCornerRadiusOfPages()}, in front: ${getTabInFront()?.id}`);
    return div().size_full().flex().items_center().justify_center().bg(getTheme().muted)
      .when(this.tabId !== null, (area) => area
        .child(div().w(300).h(200).child(TabPage.new(this.tabId).size_full().rounded(14))));
  }
}"#;

const LAYOUT: &str = r#"{
  "row": [{ "mod": "vertical-tabs", "size": 240 }, { "pages": true, "cornerRadius": 10 }],
  "floating": [{ "mod": "glancer", "position": "fullPage", "closeOnClickOutside": false }],
  "menu": { "mods": [
    { "title": "Open", "action": "glancer.openFloatingPanel" },
    { "title": "Glance", "action": "glancer.glance" },
    { "title": "Show", "action": "glancer.show" }
  ] }
}"#;

fn open_glancer(cx: &mut TestAppContext) -> (Setup, &mut VisualTestContext) {
    let (setup, cx) = open_with(Some(LAYOUT), &[("glancer", GLANCER)], cx);
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 0, "{text}");
    (setup, cx)
}

fn count_reloads(setup: &Setup, tab: TabId) -> usize {
    let calls = setup.web.calls(tab);
    calls.iter().filter(|call| *call == "reload").count()
}

#[gpui::test]
fn shortcuts_act_on_the_page_that_a_mod_draws_over_the_shown_one(cx: &mut TestAppContext) {
    let (setup, cx) = open_glancer(cx);
    let [shown] = setup.web.open_tabs()[..] else {
        panic!("there should be one tab");
    };
    choose_menu_item("Mods", "Open", cx);
    choose_menu_item("Mods", "Glance", cx);
    let [_, glanced] = setup.web.open_tabs()[..] else {
        panic!(
            "the mod should have opened a tab: {:?}",
            setup.take_problems()
        );
    };
    let said = setup.take_problems();
    let expected = format!("in front: {glanced}");
    assert!(said.last().unwrap().ends_with(&expected), "{said:?}");

    // Over the page area, in the size that the mod gave it.
    let page = cx.debug_bounds(Box::leak(format!("page of tab {glanced}").into_boxed_str()));
    let page = page.expect("the page should be drawn");
    assert_eq!((page.size.width, page.size.height), (px(300.), px(200.)));
    let pages = cx.debug_bounds("pages").unwrap();
    assert!(pages.contains(&page.center()), "{pages:?} {page:?}");

    press_keys("cmd-r", cx);
    assert_eq!(count_reloads(&setup, glanced), 1);
    assert_eq!(count_reloads(&setup, shown), 0);
    setup.web.set_url(shown, "https://shown.example/", cx);
    setup
        .web
        .set_url(glanced, "https://glanced.example/page", cx);
    press_keys("cmd-shift-c", cx);
    cx.run_until_parked();
    let copied = cx.update(|_, cx| cx.read_from_clipboard()?.text());
    assert_eq!(copied.as_deref(), Some("https://glanced.example/page"));

    // Closing it puts the shown tab in front again.
    press_keys("cmd-w", cx);
    assert_eq!(setup.web.open_tabs(), [shown]);
    press_keys("cmd-r", cx);
    assert_eq!(count_reloads(&setup, shown), 1);
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

#[gpui::test]
fn only_the_page_in_the_page_area_has_round_corners(cx: &mut TestAppContext) {
    let (setup, cx) = open_glancer(cx);
    let [shown] = setup.web.open_tabs()[..] else {
        panic!("there should be one tab");
    };
    assert_eq!(setup.web.corner_radius_of(shown), 10.);
    choose_menu_item("Mods", "Open", cx);
    choose_menu_item("Mods", "Glance", cx);
    let [_, glanced] = setup.web.open_tabs()[..] else {
        panic!("the mod should have opened a tab");
    };
    // Its cut corners would show the page beneath, not what the mod drew.
    assert_eq!(setup.web.corner_radius_of(glanced), 0.);
    assert_eq!(setup.web.corner_radius_of(shown), 10.);
    let said = setup.take_problems();
    assert!(
        said.last().unwrap().contains("corners of pages: 10,"),
        "{said:?}"
    );

    // Shown in the page area, it has the corners of the page area.
    choose_menu_item("Mods", "Show", cx);
    assert_eq!(setup.web.corner_radius_of(glanced), 10.);
    assert_eq!(setup.web.corner_radius_of(shown), 0.);
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}
