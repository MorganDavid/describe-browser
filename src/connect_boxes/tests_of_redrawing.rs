//! A change runs the mods that read it, and no others. A panel that reads nothing of what
//! changed isn't drawn again, and still works.

use super::{
    tests::*,
    tests_of_test_config::{color_at, watch_for},
};
use crate::{
    fake_web_engine::make_icon_file,
    reactivity::{Key, when_something_changes},
    site_icons::PageIconEvent,
    temporary_folder::TemporaryFolder,
};
use gpui::{Modifiers, Rgba, TestAppContext, VisualTestContext, point, px, rgb};
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
    time::Duration,
};

const PANEL: &str = "panel vertical-tabs";

/// Says "drawn" each time it is drawn, also if its code doesn't run: a long list asks for its
/// rows every time. At the top is a button, which says what is in the field below it.
const PANEL_THAT_READS_NOTHING: &str = r##"import { View, div, uniform_list } from "gpui-kit";
import { Input, InputState, v_flex } from "gpui-base";
export default class TestMod extends View {
  init() { this.field = InputState.new({}); }
  render() {
    const drawRows = ({ start, end }) => {
      console.log("drawn");
      return Array.from({ length: end - start }, () => div().h(20));
    };
    return v_flex().size_full()
      .child(div().id("button").w_full().h(40).bg("#ff0000").hover((button) => button.bg("#00ff00"))
        .on_click(() => console.log(`typed ${this.field.value()}`)))
      .child(Input.new(this.field).h(40))
      .child(uniform_list("rows", 1, (index) => `${index}`, drawRows).h(40));
  }
}"##;

/// What the panel said since the last time.
fn take_said(setup: &Setup) -> Vec<String> {
    let said = setup.take_problems().into_iter();
    said.filter_map(|said| Some(said.strip_prefix("vertical-tabs info: ")?.to_string()))
        .collect()
}

/// The address bar shows this, and the panel doesn't.
fn change_the_shown_tab(setup: &Setup, cx: &mut VisualTestContext) {
    let tab = setup.web.open_tabs()[0];
    for (title, ways_to_go) in [("One", (true, false)), ("Two", (false, true))] {
        setup.web.set_title(tab, title, cx);
        setup.web.set_ways_to_go(tab, ways_to_go, cx);
    }
}

fn color_of_button(cx: &mut VisualTestContext) -> Rgba {
    color_at(PANEL, 100., 20., cx).into()
}

#[gpui::test]
fn a_reused_panel_hears_clicks_hover_and_typing(cx: &mut TestAppContext) {
    let (setup, cx) = open(Some(PANEL_THAT_READS_NOTHING), cx);
    let (red, green) = (rgb(0xff0000), rgb(0x00ff00));
    assert!(take_said(&setup).contains(&"drawn".into()));
    change_the_shown_tab(&setup, cx);
    assert!(take_said(&setup).is_empty());

    // The test window starts with the mouse in the corner, which is the panel's: on the button.
    let below_button = bounds_of(PANEL, cx).origin + point(px(100.), px(200.));
    let on_button = bounds_of(PANEL, cx).origin + point(px(100.), px(20.));
    for at in [on_button, below_button] {
        cx.simulate_mouse_move(at, None, Modifiers::default());
    }
    assert_eq!(color_of_button(cx), red);
    let button = bounds_of(PANEL, cx).origin + point(px(100.), px(20.));
    cx.simulate_mouse_move(button, None, Modifiers::default());
    assert_eq!(color_of_button(cx), green);
    take_said(&setup);
    change_the_shown_tab(&setup, cx);
    assert!(take_said(&setup).is_empty());
    assert_eq!(color_of_button(cx), green);

    click_in(PANEL, 100., 60., cx);
    cx.simulate_input("ab");
    // What a text field asks for while it is drawn waits for the next frame.
    change_the_shown_tab(&setup, cx);
    take_said(&setup);
    change_the_shown_tab(&setup, cx);
    assert!(take_said(&setup).is_empty());
    cx.simulate_input("c");
    change_the_shown_tab(&setup, cx);
    click_in(PANEL, 100., 20., cx);
    assert!(take_said(&setup).contains(&"typed abc".into()));
    assert_eq!(setup.ask_for_problems(cx).1, 0);
}

/// It is drawn in every frame then, from what its code said before.
#[gpui::test]
fn a_panel_that_slides_does_not_run_its_code(cx: &mut TestAppContext) {
    let says_when_it_runs = test_mod(r#"console.log("ran");"#, "");
    let (setup, cx) = open(Some(&says_when_it_runs), cx);
    assert!(take_said(&setup).contains(&"ran".into()));
    for is_there in [false, true] {
        press_keys("cmd-s", cx);
        watch_for(32, cx);
        let before = bounds_of(PANEL, cx).left();
        watch_for(64, cx);
        assert_ne!(bounds_of(PANEL, cx).left(), before);
        assert!(!watch_for(400, cx), "it still moves");
        assert_eq!(cx.debug_bounds(PANEL).is_some(), is_there);
    }
    assert!(take_said(&setup).is_empty());
}

#[gpui::test]
fn a_turning_reload_icon_does_not_draw_another_panel(cx: &mut TestAppContext) {
    let (setup, cx) = open(Some(PANEL_THAT_READS_NOTHING), cx);
    let tab = setup.web.open_tabs()[0];
    setup.web.set_title(tab, "Ready", cx);
    watch_for(2000, cx);
    setup.web.pages_keep_loading.set(true);
    press_keys("cmd-n", cx);
    take_said(&setup);
    watch_for(1000, cx);
    let turning = cx.debug_bounds("turning icons/rotate-cw.svg");
    assert!(turning.is_some(), "it doesn't turn");
    assert!(take_said(&setup).is_empty());
}

/// Drawing the panel around a turning icon in every frame made the browser stutter, just when a
/// page changes. The real address bar, with a list in it that says when it is drawn, so that
/// this also notices if something else in it starts to ask for frames.
#[gpui::test]
fn a_turning_icon_does_not_draw_its_own_panel(cx: &mut TestAppContext) {
    let address_bar = include_str!("../../test-config/configs/checklist/mods/address-bar/main.js")
        .replace("{ View, div }", "{ View, div, uniform_list }")
        .replace(
            ".child(renderBackAndForwardButtons())",
            r#".child(renderBackAndForwardButtons())
              .child(uniform_list("drawn", 1, (index) => `${index}`, () => {
                console.log("drawn");
                return [];
              }).w(1).h(20))"#,
        );
    let (setup, cx) = open_with(None, &[("address-bar", &address_bar)], cx);
    // A list asks for its rows more than once for each draw, so this is compared below.
    let count_asked = || {
        let said = setup.take_problems();
        let drawn = said.iter().filter(|said| said.ends_with("info: drawn"));
        drawn.count()
    };
    let tab = setup.web.open_tabs()[0];
    setup.web.set_title(tab, "One", cx);
    watch_for(3000, cx);
    count_asked();
    setup.web.set_title(tab, "Two", cx);
    let one_draw = count_asked();
    assert!(one_draw > 0);

    // A new address is drawn twice: once at once, and once more when `tab-organizer` answers
    // with the tab's new address, which the list of tabs draws from.
    setup.web.start_to_load(tab, "https://next.example/", cx);
    assert!(count_asked() <= 2 * one_draw);
    assert!(cx.debug_bounds("turning icons/rotate-cw.svg").is_some());
    watch_for(20_000, cx);
    assert_eq!(count_asked(), 0);
    setup.web.set_title(tab, "Next", cx);
    assert!(cx.debug_bounds("landing icons/rotate-cw.svg").is_some());
    assert_eq!(count_asked(), one_draw);
    watch_for(3000, cx);
    assert!(cx.debug_bounds("still icons/rotate-cw.svg").is_some());
    assert_eq!(count_asked(), one_draw);
}

/// Every variant of [`Key`]. A new one doesn't compile until it has a name here. Then add it to
/// [`EVERY_KIND`], and give it a case in the test below.
fn name_kind_of(key: &Key) -> &'static str {
    match key {
        Key::Tabs => "Tabs",
        Key::Tab(_) => "Tab",
        Key::ShownTab => "ShownTab",
        Key::TabInFront => "TabInFront",
        Key::Theme => "Theme",
        Key::InstalledMods => "InstalledMods",
        Key::SiteIcons => "SiteIcons",
        Key::ConfigImages => "ConfigImages",
        Key::ImagesFromWebsites => "ImagesFromWebsites",
        Key::Downloads => "Downloads",
        Key::DataMod(_) => "DataMod",
        Key::DataModResult { .. } => "DataModResult",
        Key::Layout => "Layout",
        Key::FullScreen => "FullScreen",
    }
}

const EVERY_KIND: [&str; 14] = [
    "Tabs",
    "Tab",
    "ShownTab",
    "TabInFront",
    "Theme",
    "InstalledMods",
    "SiteIcons",
    "ConfigImages",
    "ImagesFromWebsites",
    "Downloads",
    "DataMod",
    "DataModResult",
    "Layout",
    "FullScreen",
];

const SHOWS_IMAGE_FROM_WEBSITE: &str = "reads-image-from-website";

/// What each view mod reads while it draws, as JavaScript, and what a click in it does.
const READERS: [(&str, &str, &str); 14] = [
    ("reads-nothing", "", "setAppearance('dark')"),
    ("reads-tab-list", "getOpenTabs()", ""),
    // Which tab is on screen, and the facts of that one tab.
    ("reads-shown-tab", "getShownTab()", ""),
    // The tab that shortcuts are about. A click puts the other tab in front of the shown one.
    (
        "reads-tab-in-front",
        "getTabInFront()",
        "putTabInFront(getOpenTabs().find((tab) => tab.id !== getShownTab().id).id)",
    ),
    ("reads-theme", "getTheme()", ""),
    ("reads-downloads", "getRunningDownloads()", ""),
    // `SiteIcon` reads the icon when it is drawn, not when it is described.
    (
        "reads-icon",
        "icon = SiteIcon.new('https://a.example/')",
        "",
    ),
    // The same for `Image`.
    ("reads-image", "icon = Image.new('logo.svg')", ""),
    (
        SHOWS_IMAGE_FROM_WEBSITE,
        "icon = Image.new('https://i.example/a.png')",
        "",
    ),
    (
        "reads-apples",
        "readFromDataMod('fruit', 'apples')",
        "runAction('fruit.addApple')",
    ),
    ("reads-pears", "readFromDataMod('fruit', 'pears')", ""),
    ("reads-panel-position", "getPanelPosition()", ""),
    (
        "reads-full-screen",
        "isFullScreen()",
        "runAction('reads-pears.showOrHidePanel')",
    ),
    (
        "reads-other-data-mod",
        "readFromDataMod('letters', 'all')",
        "",
    ),
];

const FRUIT: &str = "let apples = 0;
export default {
  queries: { apples: () => apples, pears: () => 5 },
  actions: { addApple: () => { apples += 1; } },
};";
const LOGO: &str = "setup/configs/test/images/logo.svg";
fn make_logo(color: &str) -> String {
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><rect width="8" height="8" fill="{color}"/></svg>"#
    )
}
const LETTERS: &str = "export default { queries: { all: () => 'abc' } };";

/// Opens a browser with every mod of [`READERS`], one above the other beside the page.
fn open_readers(cx: &mut TestAppContext) -> (Setup, &mut VisualTestContext) {
    let folder = TemporaryFolder::new();
    for (name, read, on_click) in READERS {
        let code = format!(
            r#"import {{ View, div }} from "gpui-kit";
import {{ Image, SiteIcon }} from "core/ui";
import {{ runAction }} from "core/actions";
import {{ readFromDataMod }} from "core/data";
import {{ getRunningDownloads }} from "core/downloads";
import {{ getPanelPosition }} from "core/panel";
import {{ isFullScreen }} from "core/window";
import {{ getOpenTabs, getShownTab, getTabInFront, putTabInFront }} from "core/tabs";
import {{ getTheme, setAppearance }} from "core/theme";
export default class Reader extends View {{
  render() {{
    console.log("ran");
    let icon = "";
    {read};
    return div().id("area").size_full().on_click(() => {{ {on_click} }}).child(icon);
  }}
}}"#
        );
        write_mod_in(&folder, name, &code);
    }
    folder.write(
        &format!("setup/configs/test/mods/{SHOWS_IMAGE_FROM_WEBSITE}/mod.json"),
        r#"{ "type": "view", "entry": "main.js", "core": "1",
            "websitesThisModMayShowImagesFrom": ["https://i.example/"] }"#,
    );
    write_mod_of_kind(&folder, "data", "fruit", FRUIT);
    write_mod_of_kind(&folder, "data", "letters", LETTERS);
    folder.write(LOGO, &make_logo("red"));
    folder.write(LAYOUT, &write_layout_of_readers(false));
    open_in(folder, cx)
}

const LAYOUT: &str = "setup/configs/test/layout.json";

/// Every reader, one above the other, beside the page.
fn write_layout_of_readers(page_is_first: bool) -> String {
    let panels = READERS.map(|(name, _, _)| format!(r#"{{ "mod": "{name}", "size": 40 }}"#));
    let readers = format!(r#"{{ "size": 200, "column": [{}] }}"#, panels.join(", "));
    let pages = r#"{ "pages": true }"#.to_string();
    let row = match page_is_first {
        true => [pages, readers],
        false => [readers, pages],
    };
    format!(r#"{{ "row": [{}] }}"#, row.join(", "))
}

/// One change that a person, a website or a mod can cause.
struct Change<'a> {
    what: &'a str,
    make: &'a dyn Fn(&mut VisualTestContext),
    /// The kinds of [`Key`] that this publishes, in alphabetical order.
    publishes: &'a [&'a str],
    /// The mods whose code runs once more. The code of all others doesn't run.
    runs: &'a [&'a str],
}

/// A mod runs again only when something that it read has changed. That can go wrong in two ways:
///
/// - **It runs too often.** The browser stutters, as it did after a swipe back, when every
///   change ran every mod. That is why the numbers are exact, and one mod reads nothing.
/// - **It never runs again.** Its panel shows old facts, and nothing says so. That is why every
///   kind of shared data is here. They share one way to remember what was read, but each is read
///   and published in its own part of the code, where either can be forgotten.
///
/// All of a mod runs at most once for each frame. So one action that publishes several keys at
/// once still counts as one run.
///
/// What isn't shared data isn't here:
///
/// - **What a mod keeps on `this`.** Nobody else knows when that changes, so the mod calls
///   `cx.notify()` itself.
/// - **Hooks**, such as `tab.onOpen`. They tell data mods that something happened, and redraw
///   nothing. If a data mod then has a different answer, that is a `DataModResult`.
#[gpui::test]
fn every_kind_of_change_runs_only_the_mods_that_read_it(cx: &mut TestAppContext) {
    let (setup, cx) = open_readers(cx);
    press_keys("cmd-n", cx);
    let [in_background, on_screen] = setup.web.open_tabs()[..] else {
        panic!("there should be two tabs");
    };
    let download = start_download(&setup, cx);
    wait_until_saves_are_noticed(cx);
    let published = Rc::new(RefCell::new(BTreeSet::new()));
    let heard = published.clone();
    cx.update(|_, cx| {
        let note = move |key: Key, _: &mut gpui::App| {
            heard.borrow_mut().insert(name_kind_of(&key));
        };
        when_something_changes(note, cx);
    });

    let changes = [
        // `Tab` is one tab: its title, address or whether it loads. `Tabs` is the whole list.
        // It changes when a tab opens or closes, and also when anything in it does, so a
        // changed tab publishes both. Whoever reads only the tab on screen must not run for a
        // page that loads in the background.
        Change {
            what: "a tab in the background gets a title",
            make: &|cx| setup.web.set_title(in_background, "Background", cx),
            publishes: &["Tab", "Tabs"],
            runs: &["reads-tab-list"],
        },
        // The same two keys, but now it is the tab that the other mod reads.
        Change {
            what: "the tab on screen gets a title",
            make: &|cx| setup.web.set_title(on_screen, "On screen", cx),
            publishes: &["Tab", "Tabs"],
            runs: &["reads-tab-list", "reads-shown-tab", "reads-tab-in-front"],
        },
        // `ShownTab` is only which tab is on screen, not what is in it. Both tabs also note
        // when they were last seen, so `Tab` and `Tabs` are published too. It is all one
        // change, so nobody runs twice.
        Change {
            what: "another tab comes on screen",
            make: &|cx| press_keys("ctrl-tab", cx),
            publishes: &["ShownTab", "Tab", "TabInFront", "Tabs"],
            runs: &["reads-tab-list", "reads-shown-tab", "reads-tab-in-front"],
        },
        // `TabInFront` is which tab shortcuts are about. A mod puts another in front of the
        // shown one, such as one whose page it draws over it. Which tab is on screen stays.
        Change {
            what: "another tab is put in front",
            make: &|cx| click_in("panel reads-tab-in-front", 20., 20., cx),
            publishes: &["TabInFront"],
            runs: &["reads-tab-in-front"],
        },
        // The icon of any website, which comes later than its page. It isn't part of `Tab`:
        // pages of one website can share an icon. There is one key for all icons, so a mod with
        // any icon runs. Here a page begins to load, so its icon is on its way.
        Change {
            what: "an icon is on its way",
            make: &|cx| {
                let url = "https://b.example/".into();
                let tab = in_background;
                setup.web.icons.tell(PageIconEvent::Loads { tab, url });
                cx.run_until_parked();
            },
            publishes: &["SiteIcons"],
            runs: &["reads-icon"],
        },
        // The files in `images/` of the config. There is one key for all of them, as for icons.
        Change {
            what: "an image is saved",
            make: &|cx| {
                setup.folder.write(LOGO, &make_logo("blue"));
                wait_until_saves_are_noticed(cx);
            },
            publishes: &["ConfigImages"],
            runs: &["reads-image"],
        },
        // An image from a website is there. Its mod is drawn again from what it described before,
        // and no code runs: a mod mustn't know whether or when an image came.
        Change {
            what: "an image from a website arrives",
            make: &|cx| {
                let address = "https://i.example/a.png";
                assert!(cx.debug_bounds("image https://i.example/a.png").is_none());
                setup
                    .web
                    .icons
                    .answer(address, Ok(make_icon_file([255, 0, 0])));
                cx.run_until_parked();
                assert!(cx.debug_bounds("image https://i.example/a.png").is_some());
            },
            publishes: &["ImagesFromWebsites"],
            runs: &[],
        },
        // The files that are arriving now. Progress is looked at twice a second, so this is one
        // such look. The list of ended downloads is in a data mod.
        Change {
            what: "more of a file arrives",
            make: &|cx| {
                setup.web.files.receive(download, "half");
                cx.executor().advance_clock(Duration::from_millis(500));
                cx.run_until_parked();
            },
            publishes: &["Downloads"],
            runs: &["reads-downloads"],
        },
        // Which mods there are, with their titles and descriptions. It says nothing about the
        // code of a mod, so it isn't `DataMod`.
        Change {
            what: "a mod is added",
            make: &|cx| {
                setup.write_mod("newcomer", &test_mod("", ""));
                wait_until_saves_are_noticed(cx);
            },
            publishes: &["InstalledMods"],
            runs: &[],
        },
        // `DataModResult` is the answer of one query, with its arguments. After an action, all
        // queries of that data mod that are in use run again, but only an answer that is
        // different is published. The number of pears is the same.
        Change {
            what: "an action changes the answer of one query",
            make: &|cx| click_in("panel reads-apples", 20., 20., cx),
            publishes: &["DataModResult"],
            runs: &["reads-apples"],
        },
        // `DataMod` is the data mod itself: another version started, or it stopped. Then
        // everyone who reads from it runs, whatever they asked, because even which queries
        // there are may be different. This version also forgot the apple, so that answer is
        // published a moment later, and whoever reads it runs a second time.
        Change {
            what: "a data mod is saved",
            make: &|cx| {
                let code = format!("{FRUIT} // Saved again.");
                write_mod_of_kind(&setup.folder, "data", "fruit", &code);
                wait_until_saves_are_noticed(cx);
            },
            publishes: &["DataMod", "DataModResult"],
            runs: &["reads-apples", "reads-apples", "reads-pears"],
        },
        // Where panels are. Views that stay are only moved, so only who asked where it is runs.
        Change {
            what: "layout.json moves the panels",
            make: &|cx| {
                setup.folder.write(LAYOUT, &write_layout_of_readers(true));
                wait_until_saves_are_noticed(cx);
            },
            publishes: &["Layout"],
            runs: &["reads-panel-position"],
        },
        // Hidden panels aren't beside anyone. Then the panel comes back, with what it drew.
        Change {
            what: "a panel is hidden",
            make: &|cx| click_in("panel reads-full-screen", 20., 20., cx),
            publishes: &["Layout"],
            runs: &["reads-panel-position"],
        },
        Change {
            what: "the panel is shown again",
            make: &|cx| click_in("panel reads-full-screen", 20., 20., cx),
            publishes: &["Layout"],
            runs: &["reads-panel-position"],
        },
        Change {
            what: "the window goes to full screen",
            make: &|cx| {
                cx.update(|window, _| {
                    window.toggle_fullscreen();
                    window.refresh();
                });
                cx.run_until_parked();
            },
            publishes: &["FullScreen"],
            runs: &["reads-full-screen"],
        },
        // The colours and the font. The colour of found words is one of the two that gpui-shell
        // doesn't know, so only who reads the theme with `getTheme()` runs.
        Change {
            what: "the colour of found words is different",
            make: &|cx| {
                let theme = include_str!("../../themes/default-light.json");
                let mut theme: serde_json::Value = serde_json::from_str(theme).unwrap();
                theme["colors"]["highlight"] = "#123456".into();
                let file = "setup/configs/test/themes/default-light.json";
                setup.folder.write(file, &theme.to_string());
                wait_until_saves_are_noticed(cx);
            },
            publishes: &["Theme"],
            runs: &["reads-theme"],
        },
        // Any other colour runs everybody, also who reads nothing: gpui-shell describes each
        // view with the colours of the theme, so every description is out of date. No other
        // change does that.
        Change {
            what: "the window turns dark",
            make: &|cx| click_in("panel reads-nothing", 20., 20., cx),
            publishes: &["Theme"],
            runs: &READERS.map(|(name, _, _)| name),
        },
    ];

    count_runs(&setup);
    published.take();
    let mut covered = BTreeSet::new();
    for Change {
        what,
        make,
        publishes,
        runs,
    } in changes
    {
        make(cx);
        let kinds = published.take();
        assert_eq!(Vec::from_iter(kinds.iter().copied()), publishes, "{what}");
        let mut expected = BTreeMap::new();
        for name in runs {
            *expected.entry(name.to_string()).or_insert(0) += 1;
        }
        assert_eq!(count_runs(&setup), expected, "{what}");
        covered.extend(kinds);
    }
    assert_eq!(covered, EVERY_KIND.into());
    assert!(cx.debug_bounds("mod-problems").is_none());
}

/// How often the code of each mod ran since the last time. Those that didn't aren't in it.
fn count_runs(setup: &Setup) -> BTreeMap<String, usize> {
    let mut runs = BTreeMap::new();
    for said in setup.take_problems() {
        if let Some(name) = said.strip_suffix(" info: ran") {
            *runs.entry(name.to_string()).or_insert(0) += 1;
        }
    }
    runs
}

/// Until it has a place. Nothing of it has arrived.
fn start_download(setup: &Setup, cx: &mut VisualTestContext) -> uuid::Uuid {
    let tab = setup.web.open_tabs()[0];
    let url = "https://example.com/a.txt";
    let download = setup.web.files.send(tab, url, "a.txt", Some(20), cx);
    let file = setup.folder.path().join("home/Downloads/a.txt");
    cx.simulate_new_path_selection(|_| Some(file));
    cx.run_until_parked();
    download
}
