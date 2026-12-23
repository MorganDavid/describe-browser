//! What mods can do wrong with `core/page`, and when a page has no answer. What it does in a
//! page is tested with the real one, in tests/site_mods_in_webkit.rs.

use super::tests::*;
use gpui::{TestAppContext, VisualTestContext};
use std::time::Duration;

/// Runs this in a click, with `page` for everything in `core/page` and `tabId` for the tab.
fn click_mod(code: &str) -> String {
    let code = format!(
        "const tabId = core.getShownTab()?.id;\n(async () => {{ {code} }})().catch((error) => \
         console.log(`refused: ${{error.message}}`));"
    );
    format!(
        "import * as page from \"core/page\";\n{}",
        test_mod("", &code)
    )
}

fn take_said(setup: &Setup) -> Vec<String> {
    let said = setup.take_problems().into_iter();
    said.filter_map(|said| Some(said.strip_prefix("vertical-tabs info: ")?.to_string()))
        .collect()
}

/// Returns the only thing that the mod said.
fn run(code: &str, cx: &mut TestAppContext) -> String {
    let (setup, cx) = open(Some(&click_mod(code)), cx);
    let tab = setup.web.open_tabs()[0];
    setup.web.set_text(tab, "One needle, two Needles.");
    click_panel(100., cx);
    wait_until_saves_are_noticed(cx);
    let said = take_said(&setup);
    assert_eq!(said.len(), 1, "{code}: {said:?}");
    assert!(setup.web.highlights(tab).is_empty());
    said[0].clone()
}

#[gpui::test]
fn a_mistake_says_what_to_write(cx: &mut TestAppContext) {
    for (code, expected) in [
        (
            "await page.findInPage({ tabId, text: 'a', matchcase: true });",
            "findInPage() has no option \"matchcase\". It has: tabId, text, matchCase",
        ),
        (
            "await page.findInPage({ tabId });",
            "findInPage() needs `text`",
        ),
        (
            "await page.findInPage({ tabId: 'first', text: 'a' });",
            "findInPage() needs the `id` of a tab",
        ),
        (
            "await page.findInPage({ tabId, text: 'a', limit: 1.5 });",
            "`limit` of findInPage() is a whole number",
        ),
        (
            "await page.findInPage({ tabId, text: '(', pattern: true });",
            "findInPage() failed: missing )",
        ),
        (
            "const { matches } = await page.findInPage({ tabId, text: 'needle' });
             page.highlightRanges({ tabId, highlightName: 'a', ranges: matches });",
            "highlightRanges() needs a range, but got a whole match. Use its `range`",
        ),
        (
            "page.highlightRanges({ tabId, highlightName: 'a', ranges: [], themeColor: 'yellow' });",
            "the theme has no colour \"yellow\". It has: background, foreground",
        ),
        (
            "page.highlightRanges({ tabId, ranges: [] });",
            "highlightRanges() needs `highlightName`",
        ),
        (
            "page.scrollToRange({ tabId, range: { start: 4, end: 4, text: '' } });",
            "a range of scrollToRange() is like { start: 4, end: 10, text: \"needle\" }",
        ),
    ] {
        let said = run(code, &mut cx.new_app());
        assert!(said.contains(expected), "{said}");
    }
}

#[gpui::test]
fn a_tab_without_a_page_has_no_text(cx: &mut TestAppContext) {
    let find_everywhere = "
        const range = { start: 4, end: 10, text: 'needle' };
        for (const { id } of core.getOpenTabs()) {
            const found = await page.findInPage({ tabId: id, text: 'needle' });
            page.highlightRanges({ tabId: id, highlightName: 'a', ranges: [range] });
            page.scrollToRange({ tabId: id, range });
            console.log(JSON.stringify([found.count, found.matches[1]]));
        }
        const { count } = await page.findInPage({ tabId: core.getShownTab().id, text: '' });
        console.log(count);";
    let mut first = cx.new_app();
    let (setup, window) = open(None, &mut first);
    press_keys("cmd-n", window);
    wait_until_saves_are_noticed(window);
    setup.write_mod("vertical-tabs", &click_mod(find_everywhere));
    let (setup, cx) = open_again(setup, cx);
    // Only the tab on screen has loaded.
    let tabs = setup.web.open_tabs();
    assert_eq!(tabs.len(), 1);
    setup.web.set_text(tabs[0], "One needle, two Needles.");
    click_panel(100., cx);
    let second = r#"{"range":{"start":16,"end":22,"text":"Needle"},"before":"One needle, two ","after":"s."}"#;
    let expected = ["[0,null]".to_string(), format!("[2,{second}]"), "0".into()];
    assert_eq!(take_said(&setup), expected);
    assert_eq!(setup.web.highlights(tabs[0]).len(), 1);
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 0, "{text}");
}

#[gpui::test]
fn nobody_waits_forever_for_a_busy_page(cx: &mut TestAppContext) {
    let find = "const { count } = await page.findInPage({ tabId, text: 'needle' });
                console.log(`found ${count}`);";
    let (setup, cx) = open(Some(&click_mod(find)), cx);
    setup.web.make_busy(setup.web.open_tabs()[0]);
    click_panel(100., cx);
    let wait = |seconds, cx: &mut VisualTestContext| {
        cx.executor().advance_clock(Duration::from_secs(seconds));
        cx.run_until_parked();
    };
    wait(4, cx);
    assert!(take_said(&setup).is_empty());
    wait(2, cx);
    let said = take_said(&setup);
    assert!(
        said[0].ends_with("the page is too busy to search it"),
        "{said:?}"
    );
}

#[gpui::test]
fn data_mods_can_use_pages_in_actions_but_not_in_queries(cx: &mut TestAppContext) {
    let data_mod = r#"import * as page from "core/page";
import { getShownTab } from "core/tabs";
const color = async () => {
  const tabId = getShownTab().id;
  const { matches } = await page.findInPage({ tabId, text: "needle" });
  page.highlightRanges({ tabId, highlightName: "found", ranges: matches.map(({ range }) => range) });
  return matches.length;
};
export default { queries: { color }, actions: { color } };"#;
    let (setup, cx) = open_with_data_mod(
        data_mod,
        r#"this.reading = readFromDataMod("numbers", "color");"#,
        r#"runAction("numbers.color").then(() => {
            console.log(this.reading.error);
        });"#,
        cx,
    );
    let tab = setup.web.open_tabs()[0];
    setup.web.set_text(tab, "One needle.");
    click_panel(100., cx);
    let said = setup.take_problems().join("\n");
    let refused = "findInPage() can't be used in a query. Call it from an action or event.";
    assert!(said.contains(refused), "{said}");
    let highlights = setup.web.highlights(tab);
    assert_eq!(highlights.len(), 1, "{said}");
    assert_eq!(highlights[0].owner, "numbers");
}

#[gpui::test]
fn a_page_can_not_be_changed_while_drawing(cx: &mut TestAppContext) {
    let draws = r#"const tabId = core.getShownTab().id;
        page.highlightRanges({ tabId, highlightName: "a", ranges: [] });"#;
    let code = test_mod(draws, "");
    let code = format!("import * as page from \"core/page\";\n{code}");
    let (setup, cx) = open(Some(&code), cx);
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 1);
    assert!(
        text.contains("highlightRanges() can't be used while drawing"),
        "{text}"
    );
}
