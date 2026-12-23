//! `TabPage` and the tab in front: a mod draws another tab's page over the shown one, as a
//! glance does, and shortcuts act on that tab. Only the web engine is faked.

use super::{tests::*, tests_of_floating_panels::choose_menu_item};
use crate::tabs::TabId;
use gpui::{TestAppContext, VisualTestContext, px};

/// Opens a tab in the background, puts it in front, and draws its page in a box of 300 × 200
/// in the middle of the page area. Says which tab is in front each time it draws.
/// Its action `glance` opens a tab in the background, puts it in front, and draws its page in
/// a box of 300 × 200 in the middle of the page area. Says which tab is in front each time it
/// draws. The fake web engine gives every page the same address, so it says the `id`.
const GLANCER: &str = r#"import { View, div } from "gpui-kit";
import { getTabInFront, openTab, putTabInFront } from "core/tabs";
import { getTheme } from "core/theme";
import { TabPage } from "core/ui";
export default class Glancer extends View {
  actions = {
    glance: () => {
      this.tabId = openTab("https://glanced.example/", { show: false });
      putTabInFront(this.tabId);
    },
  };
  init(props, cx) {
    this.cx = cx;
    this.tabId = null;
  }
  render() {
    console.log(`in front: ${getTabInFront()?.id}`);
    return div().size_full().flex().items_center().justify_center().bg(getTheme().muted)
      .when(this.tabId !== null, (area) => area
        .child(div().w(300).h(200).child(TabPage.new(this.tabId).size_full())));
  }
}"#;

const LAYOUT: &str = r#"{
  "row": [{ "mod": "vertical-tabs", "size": 240 }, { "pages": true }],
  "floating": [{ "mod": "glancer", "position": "pages", "closeOnClickOutside": false }],
  "menu": { "mods": [
    { "title": "Open", "action": "glancer.openFloatingPanel" },
    { "title": "Glance", "action": "glancer.glance" }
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
        panic!("the mod should have opened a tab: {:?}", setup.take_problems());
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

    // Closing it puts the shown tab in front again.
    press_keys("cmd-w", cx);
    assert_eq!(setup.web.open_tabs(), [shown]);
    press_keys("cmd-r", cx);
    assert_eq!(count_reloads(&setup, shown), 1);
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}
