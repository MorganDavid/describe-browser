//! Makes the black boxes and connects them. The boxes don't look for each
//! other, so this is the place to see who talks to whom. The whole map is in
//! docs/architecture.html.

use crate::{
    browser::{Browser, PageEvent, WebEngine},
    browser_window::{BrowserWindow, reserve_shortcuts},
    core_api_for_mods::core_api_for_mods,
    mod_finder::{ModFailure, ModFinder},
    mod_runtime::ModRuntime,
    reactivity::when_something_changes,
};
use futures::channel::mpsc::UnboundedReceiver;
use gpui::{App, Entity, Window, prelude::*};

/// Fills `window` with a browser. `report_failure` hears about mods that don't
/// work.
pub fn connect_boxes(
    engine: Box<dyn WebEngine>,
    events: UnboundedReceiver<PageEvent>,
    mod_finder: &ModFinder,
    report_failure: impl Fn(&ModFailure) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> Entity<BrowserWindow> {
    let browser = cx.new(|cx| Browser::new(engine, events, reserve_shortcuts, window, cx));

    let core_api = core_api_for_mods(&browser, window.window_handle());
    let mod_runtime = ModRuntime::new(core_api, report_failure, cx)
        .expect("the JavaScript engine should always start");
    let types = mod_runtime.type_declarations();
    if let Err(error) = types.and_then(|types| mod_finder.write_types_for_editors(&types)) {
        eprintln!("could not write types for mods: {error:#}");
    }
    let vertical_tabs =
        mod_runtime.start_mod(mod_finder.find_mod_folders("vertical-tabs"), window, cx);
    when_something_changes(move |_, cx| mod_runtime.redraw_every_mod(cx), cx);

    cx.new(|cx| BrowserWindow::new(browser, vertical_tabs, window, cx))
}

/// These follow a change all the way round, with only the web engine faked.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        browser_window, fake_web_engine::FakeWeb, tabs::TabId, temporary_folder::TemporaryFolder,
    };
    use gpui::{Modifiers, MouseButton, TestAppContext, VisualTestContext, point, px};
    use std::{cell::RefCell, path::Path, rc::Rc};

    struct Setup {
        web: FakeWeb,
        /// Has `setup`, the setup folder, in it.
        folder: TemporaryFolder,
        failures: Rc<RefCell<Vec<ModFailure>>>,
    }

    /// Opens a browser with the real shipped mods and, if there is one, your own
    /// copy of `vertical-tabs`.
    fn open<'a>(
        your_vertical_tabs: Option<&str>,
        cx: &'a mut TestAppContext,
    ) -> (Setup, &'a mut VisualTestContext) {
        cx.update(|cx| {
            gpui_shell::init(cx);
            browser_window::init(cx);
        });
        let (web, events) = FakeWeb::new();
        let setup = Setup {
            web,
            folder: TemporaryFolder::new(),
            failures: Rc::default(),
        };
        if let Some(code) = your_vertical_tabs {
            let description = r#"{ "type": "view", "entry": "main.js", "core": "1" }"#;
            let write = |file, text| {
                let path = format!("setup/mods/vertical-tabs/{file}");
                setup.folder.write(&path, text);
            };
            write("mod.json", description);
            write("main.js", code);
        }
        let shipped_mods = Path::new(env!("CARGO_MANIFEST_DIR")).join("mods");
        let mod_finder = ModFinder::new(setup.folder.path().join("setup"), shipped_mods);
        let engine = Box::new(setup.web.clone());
        let heard = setup.failures.clone();
        let report = move |failure: &ModFailure| heard.borrow_mut().push(failure.clone());
        let (_, cx) = cx.add_window_view(|window, cx| {
            let browser_window = connect_boxes(engine, events, &mod_finder, report, window, cx);
            OnlyChild(browser_window)
        });
        cx.run_until_parked();
        (setup, cx)
    }

    /// Test windows need a view made on the spot.
    struct OnlyChild(Entity<BrowserWindow>);

    impl Render for OnlyChild {
        fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
            self.0.clone()
        }
    }

    /// A mod that fills the panel, so that it can be clicked anywhere. `report`
    /// shows a value to the test, as the address given to the first tab.
    fn test_mod(render: &str, on_click: &str) -> String {
        format!(
            r#"import {{ View, div }} from "gpui-kit";
import * as core from "core/tabs";
const report = (value) => core.navigateTab(core.getOpenTabs()[0].id, JSON.stringify(value));
export default class TestMod extends View {{
  render(cx) {{
    this.renders = (this.renders ?? 0) + 1;
    {render}
    return div().id("area").size_full().on_click(() => {{ {on_click} }});
  }}
}}"#
        )
    }

    impl Setup {
        /// Reloads the tab on screen, to see which one it is.
        fn find_shown_tab(&self, cx: &mut VisualTestContext) -> Option<TabId> {
            let tabs = self.web.open_tabs();
            let reloads = |tab: &TabId| {
                let calls = self.web.calls(*tab);
                calls.iter().filter(|call| *call == "reload").count()
            };
            let before: Vec<_> = tabs.iter().map(reloads).collect();
            cx.simulate_keystrokes("cmd-r");
            let mut shown = tabs.iter().zip(before);
            shown
                .find(|(tab, before)| reloads(tab) > *before)
                .map(|(tab, _)| *tab)
        }

        /// Clicks a [`test_mod`], and returns what it reported.
        fn click_and_get_report(&self, cx: &mut VisualTestContext) -> serde_json::Value {
            click_panel(100., cx);
            let calls = self.web.calls(self.web.open_tabs()[0]);
            let report = calls.last().unwrap().strip_prefix("load ").unwrap();
            serde_json::from_str(report).unwrap()
        }

        fn only_failure(&self) -> String {
            let failures = self.failures.borrow();
            assert_eq!(failures.len(), 1, "{failures:?}");
            failures[0].to_string()
        }
    }

    fn click_panel(y: f32, cx: &mut VisualTestContext) {
        cx.simulate_click(point(px(60.), px(y)), Modifiers::default());
        cx.run_until_parked();
    }

    /// Clicks down the panel, and returns each tab that showed, in order.
    fn click_every_row(setup: &Setup, cx: &mut VisualTestContext) -> Vec<TabId> {
        let mut seen = Vec::new();
        for y in (0..200).step_by(5) {
            click_panel(y as f32, cx);
            seen.extend(setup.find_shown_tab(cx));
        }
        seen.dedup();
        seen
    }

    #[gpui::test]
    fn clicking_a_title_in_the_shipped_mod_shows_that_tab(cx: &mut TestAppContext) {
        let (setup, cx) = open(None, cx);
        cx.simulate_keystrokes("cmd-t cmd-t");
        let tabs = setup.web.open_tabs();
        assert_eq!(tabs.len(), 3);
        // Start from the first, so that each click has something to change.
        cx.simulate_keystrokes("ctrl-tab");
        assert_eq!(click_every_row(&setup, cx), tabs);

        // Switching never loads a page again.
        for tab in tabs {
            let calls = setup.web.calls(tab);
            let loads = calls.iter().filter(|call| call.starts_with("load "));
            assert_eq!(loads.count(), 1);
        }
        assert!(setup.failures.borrow().is_empty());
    }

    #[gpui::test]
    fn the_menu_still_opens_over_a_mod(cx: &mut TestAppContext) {
        let (_setup, cx) = open(None, cx);
        let on_a_title = point(px(60.), px(20.));
        cx.simulate_mouse_down(on_a_title, MouseButton::Right, Modifiers::default());
        cx.run_until_parked();
        assert!(cx.debug_bounds("menu").is_some());
    }

    #[gpui::test]
    fn your_copy_hears_of_new_titles_but_not_of_the_same_one(cx: &mut TestAppContext) {
        let code = test_mod(
            "this.titles = core.getOpenTabs().map((tab) => tab.title);",
            "report([this.renders, ...this.titles]);",
        );
        let (setup, cx) = open(Some(&code), cx);
        let tab = setup.web.open_tabs()[0];
        let renders = setup.click_and_get_report(cx)[0].as_u64().unwrap();

        setup.web.set_title(tab, "News", cx);
        let expected = serde_json::json!([renders + 1, "News"]);
        assert_eq!(setup.click_and_get_report(cx), expected);
        setup.web.set_title(tab, "News", cx);
        assert_eq!(setup.click_and_get_report(cx), expected);
    }

    #[gpui::test]
    fn a_hundred_changes_at_once_cause_one_redraw(cx: &mut TestAppContext) {
        let code = test_mod(
            "",
            r#"if (this.done) return report([this.renders, core.getOpenTabs().length]);
               this.done = true;
               for (let i = 0; i < 100; i++) core.openTab("https://example.com/");
               report([this.renders, core.getOpenTabs().length]);"#,
        );
        let (setup, cx) = open(Some(&code), cx);
        let before = setup.click_and_get_report(cx);
        // Changes happen after the click, so it still saw one tab.
        assert_eq!(before[1], 1);
        let after = setup.click_and_get_report(cx);
        assert_eq!(after[1], 101);
        assert_eq!(after[0].as_u64(), before[0].as_u64().map(|count| count + 1));
    }

    #[gpui::test]
    fn mods_get_plain_facts_about_tabs(cx: &mut TestAppContext) {
        let code = test_mod(
            "",
            "report({ open: core.getOpenTabs(), shown: core.getShownTab(), now: Date.now() });",
        );
        let (setup, cx) = open(Some(&code), cx);
        let tab = setup.web.open_tabs()[0];
        setup.web.set_title(tab, "News", cx);
        let report = setup.click_and_get_report(cx);
        assert_eq!(report["shown"], report["open"][0]);

        let shown = report["shown"].as_object().unwrap();
        let names: Vec<_> = shown.keys().map(String::as_str).collect();
        let expected = ["id", "title", "url", "live", "openedAt", "lastViewedAt"];
        assert_eq!(names, expected);
        assert!(shown["id"].is_string());
        assert_eq!(shown["title"], "News");
        assert_eq!(shown["url"], "https://example.com/");
        assert_eq!(shown["live"], "ready");
        let now = report["now"].as_f64().unwrap();
        for time in ["openedAt", "lastViewedAt"] {
            let age = now - shown[time].as_f64().unwrap();
            assert!((0. ..60_000.).contains(&age), "{time} is {age} ms ago");
        }
    }

    #[gpui::test]
    fn mods_can_ask_for_every_change(cx: &mut TestAppContext) {
        let code = test_mod(
            "",
            r#"const [first, second] = core.getOpenTabs();
               core.goBackInTab(first.id);
               core.goForwardInTab(first.id);
               core.reloadTab(first.id);
               core.navigateTab(first.id, "https://apple.com/");
               core.closeTab(second.id);
               // These have gone by the time this runs, or never existed.
               core.showTab(second.id);
               core.closeTab("no such tab");
               core.navigateTab("", "https://example.com/");"#,
        );
        let (setup, cx) = open(Some(&code), cx);
        cx.simulate_keystrokes("cmd-t");
        let tabs = setup.web.open_tabs();
        assert_eq!(setup.find_shown_tab(cx), Some(tabs[1]));

        click_panel(100., cx);
        assert_eq!(setup.web.open_tabs(), [tabs[0]]);
        assert_eq!(
            setup.web.calls(tabs[0])[1..],
            ["back", "forward", "reload", "load https://apple.com/"]
        );
        assert_eq!(setup.find_shown_tab(cx), Some(tabs[0]));
    }

    #[gpui::test]
    fn with_no_tab_open_nothing_is_shown(cx: &mut TestAppContext) {
        let code = test_mod(
            "this.shown = core.getShownTab();",
            "core.openTab(`https://shown-was-${this.shown}/`);",
        );
        let (setup, cx) = open(Some(&code), cx);
        cx.simulate_keystrokes("cmd-w");
        assert!(setup.web.open_tabs().is_empty());
        click_panel(100., cx);
        let tab = setup.web.open_tabs()[0];
        assert_eq!(setup.web.calls(tab), ["load https://shown-was-null/"]);
        assert_eq!(setup.find_shown_tab(cx), Some(tab));
    }

    #[gpui::test]
    fn changing_a_tab_while_drawing_is_an_error_with_file_and_line(cx: &mut TestAppContext) {
        let code = test_mod("core.closeTab(core.getShownTab()?.id ?? '');", "");
        let (setup, cx) = open(Some(&code), cx);
        let failure = setup.only_failure();
        for expected in [
            "vertical-tabs: ",
            "closeTab() can't be used while drawing",
            "setup/mods/vertical-tabs/main.js:7:",
        ] {
            assert!(failure.contains(expected), "{failure}");
        }
        assert!(setup.find_shown_tab(cx).is_some());
    }

    #[gpui::test]
    fn the_shipped_mod_takes_over_from_a_copy_that_does_not_load(cx: &mut TestAppContext) {
        for code in [
            "export default class {",
            r#"import { getTabs } from "core/tabs";"#,
            r#"import { x } from "./missing.js";"#,
        ] {
            let mut cx = cx.new_app();
            let (setup, cx) = open(Some(code), &mut cx);
            let failure = setup.only_failure();
            assert!(failure.starts_with("vertical-tabs: "), "{failure}");
            assert!(failure.contains("setup/mods/vertical-tabs/main.js"));
            let bounds = cx.debug_bounds("mod-failures").unwrap();

            cx.simulate_keystrokes("cmd-t");
            let tabs = setup.web.open_tabs();
            click_panel(f32::from(bounds.bottom()) + 20., cx);
            assert_eq!(setup.find_shown_tab(cx), Some(tabs[0]));
        }
    }

    #[gpui::test]
    fn the_page_is_usable_when_a_mod_can_not_draw(cx: &mut TestAppContext) {
        let code = test_mod(r#"throw new Error("oh no");"#, "");
        let (setup, cx) = open(Some(&code), cx);
        let failure = setup.only_failure();
        assert!(failure.starts_with("vertical-tabs: "), "{failure}");
        assert!(failure.contains("oh no"), "{failure}");

        cx.simulate_keystrokes("cmd-t");
        let tabs = setup.web.open_tabs();
        assert_eq!(tabs.len(), 2);
        assert_eq!(setup.find_shown_tab(cx), Some(tabs[1]));
        // Failing in the same way again isn't news.
        assert_eq!(setup.failures.borrow().len(), 1);
    }

    #[gpui::test]
    fn starting_writes_types_to_the_setup_folder(cx: &mut TestAppContext) {
        let (setup, _) = open(None, cx);
        let types = setup.folder.read("setup/types/core.d.ts");
        assert!(types.contains(r#"declare module "core/tabs""#));
        assert!(types.contains("export function getOpenTabs(): readonly Tab[];"));
        assert!(setup.folder.read("setup/jsconfig.json").contains("checkJs"));
    }
}
