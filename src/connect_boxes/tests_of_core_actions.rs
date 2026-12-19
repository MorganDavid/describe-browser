//! What view mods can do with `runAction` of `core/actions`, which runs any action there is.

use super::{
    tests::*, tests_of_floating_panels::*, tests_of_test_config::watch_for,
    tests_of_vertical_tabs_template::open_vertical_tabs,
};
use crate::{browser::WebsiteData, temporary_folder::TemporaryFolder};
use gpui::{Modifiers, TestAppContext, VisualTestContext, point, px};

const MINE: &str = "panel mine";

/// A view mod with these actions, which tells what came of this code when you click it.
fn view_that_runs(actions: &str, code: &str) -> String {
    format!(
        r#"import {{ View, div }} from "gpui-kit";
import {{ runAction }} from "core/actions";
export default class Mine extends View {{
  actions = {{ {actions} }};
  init() {{ this.count = 0; }}
  render() {{ return div().id("area").size_full().on_click(() => {{
    (async () => {{ {code} }})().then(
      (result) => console.log(`got ${{JSON.stringify(result)}}`),
      (error) => console.log(`refused: ${{error.message}}`));
  }}); }}
}}"#
    )
}

/// Opens with `mine` in a row, these other mods, and your own lines for the layout.
fn open_mine<'a>(
    mine: &str,
    others: &[(&str, &str, &str)],
    cx: &'a mut TestAppContext,
) -> (Setup, &'a mut VisualTestContext) {
    let folder = TemporaryFolder::new();
    write_mod_in(&folder, "mine", mine);
    for (kind, name, code) in others {
        write_mod_of_kind(&folder, kind, name, code);
    }
    let layout = r#"{
        "row": [{ "mod": "mine", "size": 200 }, { "mod": "other", "size": 100 }, { "pages": true }],
        "floating": [{ "mod": "floats", "frameless": true }]
    }"#;
    folder.write("setup/configs/test/layout.json", layout);
    folder.write(
        "setup/configs/test/shortcuts.json",
        r#"{ "cmd-t": null, "cmd-f": null }"#,
    );
    open_in(folder, cx)
}

fn take_said(setup: &Setup) -> Vec<String> {
    let said = setup.take_problems().into_iter();
    said.filter_map(|said| Some(said.split_once(" info: ")?.1.to_string()))
        .collect()
}

fn click_mine(setup: &Setup, cx: &mut VisualTestContext) -> Vec<String> {
    // Beside the buttons of the window.
    click_in(MINE, 90., 10., cx);
    wait_until_saves_are_noticed(cx);
    take_said(setup)
}

const OTHER: &str = r#"say: ({ text }) => { console.log(`told ${text}`); return "ignored"; }"#;

#[gpui::test]
fn a_view_runs_actions_of_every_owner(cx: &mut TestAppContext) {
    let data_mod = "export default { actions: { double: ({ number }) => number * 2 } };";
    for (code, expected) in [
        // Only a data mod can answer.
        (
            r#"return runAction("numbers.double", { number: 21 });"#,
            vec!["got 42"],
        ),
        (
            r#"return runAction("other.say", { text: "hello" });"#,
            vec!["told hello", "got null"],
        ),
        // Its own action too.
        (
            r#"await runAction("mine.add"); await runAction("mine.add"); return this.count;"#,
            vec!["got 2"],
        ),
        (r#"return runAction("browser.goBack");"#, vec!["got null"]),
    ] {
        let mut cx = cx.new_app();
        let mine = view_that_runs("add: () => { this.count += 1; }", code);
        let other = view_that_runs(OTHER, "");
        let others = [
            ("data", "numbers", data_mod),
            ("view", "other", other.as_str()),
        ];
        let (setup, cx) = open_mine(&mine, &others, &mut cx);
        assert_eq!(click_mine(&setup, cx), expected, "{code}");
        let calls = setup.web.calls(setup.web.open_tabs()[0]);
        let went_back = calls.last().is_some_and(|call| call == "back");
        assert_eq!(went_back, code.contains("goBack"));
        let (text, _) = setup.ask_for_problems(cx);
        assert!(!text.contains("failed"), "{text}");
    }
}

#[gpui::test]
fn a_view_hides_itself_and_another_brings_it_back(cx: &mut TestAppContext) {
    let mine = view_that_runs("", r#"return runAction("mine.hidePanel");"#);
    let other = view_that_runs(
        "",
        r#"await runAction("mine.showPanel"); return runAction("mine.showPanel");"#,
    );
    let (setup, cx) = open_mine(&mine, &[("view", "other", &other)], cx);
    stop_motion(cx);
    for _ in 0..2 {
        // The view goes on running, so it hears that it worked.
        assert_eq!(click_mine(&setup, cx), ["got null"]);
        assert!(cx.debug_bounds(MINE).is_none());
        click_in("panel other", 90., 10., cx);
        wait_until_saves_are_noticed(cx);
        assert_eq!(take_said(&setup), ["got null"]);
        assert!(cx.debug_bounds(MINE).is_some());
    }
}

#[gpui::test]
fn a_view_opens_a_floating_panel(cx: &mut TestAppContext) {
    let mine = view_that_runs("", r#"return runAction("floats.openFloatingPanel");"#);
    let floats = view_that_runs("", "");
    let (setup, cx) = open_mine(&mine, &[("view", "floats", &floats)], cx);
    assert!(!is_floating_panel_open(cx));
    assert_eq!(click_mine(&setup, cx), ["got null"]);
    assert!(is_floating_panel_open(cx));
}

/// Each waits until the web engine says that it is done, so the second starts after the first.
#[gpui::test]
fn a_view_waits_until_website_data_is_cleared(cx: &mut TestAppContext) {
    let mine = view_that_runs(
        "",
        r#"await runAction("browser.clearCookies"); await runAction("browser.clearSiteData"); return "cleared";"#,
    );
    let other = view_that_runs(OTHER, "");
    let others = [
        ("view", "other", other.as_str()),
        ("view", "floats", other.as_str()),
    ];
    let (setup, cx) = open_mine(&mine, &others, cx);
    let website_data = setup.web.website_data.clone();
    assert_eq!(click_mine(&setup, cx), Vec::<String>::new());
    assert_eq!(website_data.cleared(), [WebsiteData::Cookies]);
    website_data.finish(cx);
    wait_until_saves_are_noticed(cx);
    assert_eq!(take_said(&setup), Vec::<String>::new());
    let both = [WebsiteData::Cookies, WebsiteData::Everything];
    assert_eq!(website_data.cleared(), both);
    website_data.finish(cx);
    wait_until_saves_are_noticed(cx);
    assert_eq!(take_said(&setup), [r#"got "cleared""#]);
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

#[gpui::test]
fn what_can_not_run_says_why(cx: &mut TestAppContext) {
    for (code, expected) in [
        (
            r#"return runAction("nobody.act");"#,
            "there is no mod \"nobody\"",
        ),
        (
            r#"return runAction("other.sya");"#,
            "has no action \"sya\". It has: say",
        ),
        (
            r#"return runAction("browser.quit");"#,
            "the browser has no action \"quit\"",
        ),
        (
            r#"return runAction("hidePanel");"#,
            "\"hidePanel\" isn't an action",
        ),
        (
            r#"return runAction("floats.hidePanel");"#,
            "\"floats\" only floats, and hidePanel is for a panel in a row",
        ),
        (
            r#"return runAction("floats.say", { text: "a" });"#,
            "isn't on screen",
        ),
        (
            r#"return runAction("other.say", "hello");"#,
            "takes the arguments as one object",
        ),
        (
            r#"return runAction("mine.fail");"#,
            "mine.fail failed: oh no",
        ),
    ] {
        let mut cx = cx.new_app();
        let mine = view_that_runs(r#"fail: () => { throw new Error("oh no"); }"#, code);
        let other = view_that_runs(OTHER, "");
        let others = [
            ("view", "other", other.as_str()),
            ("view", "floats", other.as_str()),
        ];
        let (setup, cx) = open_mine(&mine, &others, &mut cx);
        let said = click_mine(&setup, cx);
        assert_eq!(said.len(), 1, "{code}: {said:?}");
        assert!(said[0].starts_with("refused: "), "{said:?}");
        assert!(said[0].contains(expected), "{expected}: {said:?}");
    }
}

#[gpui::test]
fn a_loop_is_stopped_and_named(cx: &mut TestAppContext) {
    const LOOP: &str = "loop detected: mine is behaving badly and keeps repeating calls";
    // Two that set each other off, and one that only wants a lot at once.
    for (actions, code) in [
        (
            r#"ping: () => { this.count += 1; return runAction("other.pong"); }"#,
            r#"return runAction("mine.ping");"#,
        ),
        (
            "add: () => { this.count += 1; }",
            r#"return Promise.all(Array.from({ length: 101 }, () => runAction("mine.add")));"#,
        ),
    ] {
        let mut cx = cx.new_app();
        let mine = view_that_runs(actions, code);
        let other = view_that_runs(r#"pong: () => runAction("mine.ping")"#, "");
        let (setup, cx) = open_mine(&mine, &[("view", "other", &other)], &mut cx);
        let said = click_mine(&setup, cx);
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].contains(LOOP), "{said:?}");
        let (text, exit_code) = setup.ask_for_problems(cx);
        assert_eq!(exit_code, 1);
        // Only once, although every action of the loop failed.
        assert_eq!(
            text.matches(&format!("mine: {LOOP}\n")).count(),
            1,
            "{text}"
        );
        assert!(!text.contains("failed: "), "{text}");
        // Keys aren't a mod, so they still work. And so does the mod, a moment later.
        press_keys("cmd-r", cx);
        let tab = setup.web.open_tabs()[0];
        assert_eq!(setup.web.calls(tab).last().unwrap(), "reload");
        setup.write_mod(
            "mine",
            &view_that_runs("", r#"return runAction("browser.goBack");"#),
        );
        wait_until_saves_are_noticed(cx);
        assert_eq!(click_mine(&setup, cx), ["got null"]);
    }
}

#[gpui::test]
fn the_browser_knows_which_mod_asked(cx: &mut TestAppContext) {
    let mine = view_that_runs("", r#"return runAction("browser.closeShownTab");"#);
    let listener = r#"export default { events: {
        "tab.onClose": ({ closedBy }) => console.log(`closed by ${closedBy}`) } };"#;
    let (setup, cx) = open_mine(&mine, &[("data", "listener", listener)], cx);
    let mut said = click_mine(&setup, cx);
    said.sort();
    assert_eq!(said, ["closed by mine", "got null"]);
    press_keys("cmd-shift-t cmd-w", cx);
    wait_until_saves_are_noticed(cx);
    assert_eq!(take_said(&setup), ["closed by browser"]);
}

/// Without knowing what led to each action, nothing would notice this before the limit for one
/// mod, and slow ones would never reach that.
#[gpui::test]
fn data_mods_that_set_each_other_off_are_stopped(cx: &mut TestAppContext) {
    let data_mod = |other: &str| {
        format!(
            "import {{ runAction }} from \"core/actions\";\n\
             export default {{ actions: {{ go() {{ runAction(\"{other}.go\").catch((error) => \
             console.log(error.message)); }} }} }};"
        )
    };
    let others = [
        ("data", "ping", &*data_mod("pong")),
        ("data", "pong", &*data_mod("ping")),
    ];
    let mine = view_that_runs("", r#"return runAction("ping.go");"#);
    let (setup, cx) = open_mine(&mine, &others, cx);
    click_mine(&setup, cx);
    let (text, _) = setup.ask_for_problems(cx);
    assert!(
        text.contains("mods set each other off again and again: ping (go), pong (go)"),
        "{text}"
    );
}

#[gpui::test]
fn a_data_mod_can_not_wait_for_itself(cx: &mut TestAppContext) {
    let data_mod = r#"import { runAction } from "core/actions";
export default { actions: { first: () => runAction("self.second"), second() {} } };"#;
    let mine = view_that_runs("", r#"return runAction("self.first");"#);
    let (setup, cx) = open_mine(&mine, &[("data", "self", data_mod)], cx);
    let said = click_mine(&setup, cx);
    assert!(
        said[0].contains("a data mod can't run its own action \"second\""),
        "{said:?}"
    );
}

/// Beside the buttons of the window, at the top of the list of tabs.
#[gpui::test]
fn the_list_of_tabs_of_vertical_tabs_has_a_button_that_hides_and_pins_it(cx: &mut TestAppContext) {
    const TABS: &str = "panel vertical-tabs";
    let (setup, cx) = open_vertical_tabs(cx);
    cx.update(|window, _| window.activate_window());
    let (tabs, pages) = (bounds_of(TABS, cx), bounds_of("pages", cx));
    let hover = |at, cx: &mut VisualTestContext| {
        cx.simulate_mouse_move(at, None, Modifiers::default());
        cx.run_until_parked();
    };
    let button = point(px(92.), px(22.));
    hover(button, cx);
    click(button, cx);
    watch_for(1000, cx);
    // It stays away, although the mouse is still where it was.
    assert!(cx.debug_bounds(TABS).is_none());
    hover(pages.center(), cx);
    hover(point(px(2.), px(300.)), cx);
    watch_for(224, cx);
    assert_eq!(bounds_of(TABS, cx), tabs);
    // Only the frame of the template is before it.
    assert_eq!(bounds_of("pages", cx).left(), px(8.));
    click(button, cx);
    hover(pages.center(), cx);
    watch_for(1000, cx);
    assert_eq!(bounds_of(TABS, cx), tabs);
    assert_eq!(bounds_of("pages", cx), pages);

    // Straight from the button to the edge, without leaving the place of the list first. Also
    // while that still slides out, and past the edge.
    let at_edge = point(px(2.), px(300.));
    let past_edge = point(px(-30.), px(300.));
    for (time_after_click, to) in [(1000, at_edge), (64, at_edge), (1000, past_edge)] {
        hover(pages.center(), cx);
        click(pages.center(), cx);
        hover(button, cx);
        click(button, cx);
        watch_for(time_after_click, cx);
        hover(point(px(40.), px(160.)), cx);
        hover(to, cx);
        watch_for(224, cx);
        assert!(
            cx.debug_bounds(TABS).is_some(),
            "{time_after_click}, {to:?}"
        );
        assert_eq!(bounds_of(TABS, cx), tabs);
        press_keys("cmd-s", cx);
        assert_eq!(bounds_of("pages", cx), pages);
    }
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}
