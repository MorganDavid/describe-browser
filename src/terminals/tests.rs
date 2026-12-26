use super::{test_utilities_for_terminals::FakeTerminals, *};
use crate::{temporary_folder::TemporaryFolder, theme::Appearance};
use gpui::{
    Focusable as _, IntoElement, Render, TestAppContext, VisualTestContext, div, prelude::*,
};
use std::{fs, time::Duration};

/// Stands in for the layout: draws the views it was given, each in a row.
struct Host {
    terminals: Entity<Terminals>,
    problems: Entity<ProblemList>,
    theme: Entity<Theme>,
    permissions: Entity<Permissions>,
    views: HashMap<String, AnyView>,
    ids: Vec<String>,
}

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let views = self.ids.iter().filter_map(|id| self.views.get(id).cloned());
        div()
            .size_full()
            .flex()
            .children(views.map(|view| div().flex_1().min_w_0().h_full().child(view)))
    }
}

struct Setup {
    host: Entity<Host>,
    fake: FakeTerminals,
    folder: TemporaryFolder,
}

impl Setup {
    fn folder_of_start_scripts(&self) -> PathBuf {
        self.folder.path().join("terminal-start-scripts")
    }

    /// As when `layout.json` is used with these terminals, which are all on screen.
    fn use_layout_with(&self, ids: &[&str], cx: &mut VisualTestContext) {
        let ids: Vec<String> = ids.iter().map(|id| id.to_string()).collect();
        self.host.update_in(cx, |host, window, cx| {
            let views = host.terminals.update(cx, |terminals, cx| {
                terminals.use_terminals_with_ids(&ids, window, cx)
            });
            host.views = views;
            host.ids = ids.clone();
            let on_screen = ids.iter().cloned().collect();
            host.terminals.update(cx, |terminals, cx| {
                terminals.note_terminals_on_screen(&on_screen, cx)
            });
            cx.notify();
        });
        cx.run_until_parked();
    }

    fn terminals(&self, cx: &mut VisualTestContext) -> Entity<Terminals> {
        self.host.read_with(cx, |host, _| host.terminals.clone())
    }

    fn report(&self, cx: &mut VisualTestContext) -> String {
        let problems = self.host.read_with(cx, |host, _| host.problems.clone());
        problems.read_with(cx, |problems, _| problems.write_report().text)
    }

    fn find_terminal_with_secret(
        &self,
        secret: &str,
        cx: &mut VisualTestContext,
    ) -> Option<String> {
        let terminals = self.terminals(cx);
        terminals.read_with(cx, |terminals, cx| {
            terminals.find_terminal_with_secret(secret, cx)
        })
    }

    fn give_keyboard_to(&self, id: &str, cx: &mut VisualTestContext) -> Result<(), String> {
        let terminals = self.terminals(cx);
        let given = cx.update(|window, cx| {
            terminals.update(cx, |terminals, cx| {
                terminals.give_keyboard_to_terminal(id, window, cx)
            })
        });
        cx.run_until_parked();
        given
    }
}

fn open(cx: &mut TestAppContext) -> (Setup, &mut VisualTestContext) {
    let folder = TemporaryFolder::new();
    folder.write("permissions.json", r#"{ "allowTerminals": true }"#);
    open_in(folder, cx)
}

fn open_in(folder: TemporaryFolder, cx: &mut TestAppContext) -> (Setup, &mut VisualTestContext) {
    let fake = FakeTerminals::default();
    let (engine, scripts) = (fake.engine(), folder.path().join("terminal-start-scripts"));
    let home = folder.path().to_path_buf();
    cx.update(crate::styled_components_for_mods::init);
    let (host, cx) = cx.add_window_view(|window, cx| {
        let theme = cx.new(|cx| Theme::new(window, cx));
        let problems = cx.new(|_| ProblemList::new("/setup".into(), |_| {}));
        let permissions = Permissions::open(&home, cx);
        let home = home.clone();
        let setup = SetupOfTerminals {
            folder_of_start_scripts: scripts,
            folder_where_shells_start: home,
            setup_folder: "/setup".into(),
            config: "work".into(),
        };
        let terminals = Terminals::new(
            engine,
            setup,
            theme.clone(),
            permissions.clone(),
            problems.clone(),
            cx,
        );
        Host {
            terminals,
            problems,
            theme,
            permissions,
            views: HashMap::new(),
            ids: Vec::new(),
        }
    });
    cx.run_until_parked();
    (Setup { host, fake, folder }, cx)
}

#[gpui::test]
fn the_same_id_keeps_its_shell_a_new_one_starts_one_and_a_gone_one_ends_it(
    cx: &mut TestAppContext,
) {
    let (setup, cx) = open(cx);
    setup.use_layout_with(&["main", "second"], cx);
    assert_eq!(setup.fake.count(), 2);
    let main = setup.fake.shells.borrow()[0].clone();
    setup.use_layout_with(&["second", "main", "third"], cx);
    assert_eq!(setup.fake.count(), 3, "only the new one starts");
    assert!(main.is_kept());
    setup.use_layout_with(&["third"], cx);
    assert_eq!(setup.fake.count_kept(), 1);
    assert!(!main.is_kept(), "its shell ends");
}

#[gpui::test]
fn each_shell_has_a_secret_of_its_own_and_starts_your_shell_where_it_is_told(cx: &mut TestAppContext) {
    let (setup, cx) = open(cx);
    setup.use_layout_with(&["main", "second"], cx);
    let [main, second] = [0, 1].map(|index| setup.fake.shells.borrow()[index].clone());
    let (main_secret, second_secret) =
        cx.update(|_, cx| (main.read(cx).secret.clone(), second.read(cx).secret.clone()));
    assert_eq!(main_secret.len(), 64);
    assert_ne!(main_secret, second_secret);
    let command = cx.update(|_, cx| main.read(cx).command.clone());
    assert!(command.starts_with("/bin/bash '"), "{command}");
    assert!(!command.contains(&main_secret));
    let started_in = cx.update(|_, cx| main.read(cx).working_directory.clone());
    assert_eq!(started_in, setup.folder.path());
    assert_eq!(
        setup.find_terminal_with_secret(&main_secret, cx).as_deref(),
        Some("main")
    );
    assert_eq!(
        setup
            .find_terminal_with_secret(&second_secret, cx)
            .as_deref(),
        Some("second")
    );
    assert_eq!(setup.find_terminal_with_secret(&"0".repeat(64), cx), None);
    assert_eq!(setup.find_terminal_with_secret("", cx), None);
    // Each script deleted itself, as the real one does.
    let scripts = fs::read_dir(setup.folder_of_start_scripts()).unwrap();
    assert_eq!(scripts.count(), 0);
}

#[gpui::test]
fn a_shell_that_ended_is_started_again_with_enter_and_a_new_secret(cx: &mut TestAppContext) {
    let (setup, cx) = open(cx);
    setup.use_layout_with(&["main"], cx);
    setup.give_keyboard_to("main", cx).unwrap();
    let first = setup.fake.newest();
    let old_secret = cx.update(|_, cx| first.read(cx).secret.clone());
    cx.update(|_, cx| first.end(cx));
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    assert!(!first.is_kept());
    assert!(cx.debug_bounds("terminal main").is_some());
    assert_eq!(setup.find_terminal_with_secret(&old_secret, cx), None);
    // The message has the keyboard, as the shell had.
    cx.simulate_keystrokes("enter");
    assert_eq!(setup.fake.count(), 2);
    let second = setup.fake.newest();
    let new_secret = cx.update(|_, cx| second.read(cx).secret.clone());
    assert_ne!(new_secret, old_secret);
    assert_eq!(
        setup.find_terminal_with_secret(&new_secret, cx).as_deref(),
        Some("main")
    );
    let has_keyboard =
        cx.update(|window, cx| second.state.read(cx).focus_handle(cx).is_focused(window));
    assert!(has_keyboard, "the new shell has the keyboard");
}

#[gpui::test]
fn a_shell_that_can_not_start_is_a_problem_and_leaves_no_script(cx: &mut TestAppContext) {
    let (setup, cx) = open(cx);
    setup
        .fake
        .next_start_fails_with
        .replace(Some("no Metal here".into()));
    setup.use_layout_with(&["main"], cx);
    assert_eq!(setup.fake.count(), 0);
    let report = setup.report(cx);
    assert!(
        report.contains("The terminal \"main\" couldn't start your shell: no Metal here"),
        "{report}"
    );
    let scripts = fs::read_dir(setup.folder_of_start_scripts()).unwrap();
    assert_eq!(scripts.count(), 0, "its secret doesn't wait on disk");
    setup.give_keyboard_to("main", cx).unwrap();
    cx.simulate_keystrokes("enter");
    assert_eq!(setup.fake.count(), 1, "Enter tries again");
    let report = setup.report(cx);
    assert!(!report.contains("couldn't start"), "{report}");
}

#[gpui::test]
fn a_terminal_that_is_not_drawn_is_hidden_but_keeps_its_shell(cx: &mut TestAppContext) {
    let (setup, cx) = open(cx);
    setup.use_layout_with(&["main"], cx);
    let shell = setup.fake.newest();
    assert!(cx.update(|_, cx| shell.read(cx).is_shown));
    let terminals = setup.terminals(cx);
    let note = |ids: &[&str], cx: &mut VisualTestContext| {
        let ids = ids.iter().map(|id| id.to_string()).collect();
        cx.update(|_, cx| {
            terminals.update(cx, |terminals, cx| {
                terminals.note_terminals_on_screen(&ids, cx)
            })
        });
    };
    note(&[], cx);
    assert!(!cx.update(|_, cx| shell.read(cx).is_shown));
    assert!(shell.is_kept());
    note(&["main"], cx);
    assert!(cx.update(|_, cx| shell.read(cx).is_shown));
}

#[gpui::test]
fn a_new_terminal_is_hidden_until_it_is_drawn(cx: &mut TestAppContext) {
    let (setup, cx) = open(cx);
    setup.host.update_in(cx, |host, window, cx| {
        let ids = vec!["main".to_string()];
        host.views = host.terminals.update(cx, |terminals, cx| {
            terminals.use_terminals_with_ids(&ids, window, cx)
        });
    });
    assert!(!cx.update(|_, cx| setup.fake.newest().read(cx).is_shown));
}

#[gpui::test]
fn giving_the_keyboard_to_a_terminal_that_is_not_there_says_which_there_are(
    cx: &mut TestAppContext,
) {
    let (setup, cx) = open(cx);
    let error = setup.give_keyboard_to("main", cx).unwrap_err();
    assert!(error.contains("It has none"), "{error}");
    setup.use_layout_with(&["main", "second"], cx);
    let error = setup.give_keyboard_to("thrid", cx).unwrap_err();
    assert_eq!(
        error,
        "there is no terminal \"thrid\" in layout.json. It has \"main\", \"second\""
    );
}

#[gpui::test]
fn terminals_follow_the_theme(cx: &mut TestAppContext) {
    let (setup, cx) = open(cx);
    let theme = setup.host.read_with(cx, |host, _| host.theme.clone());
    let pretend = |appearance, cx: &mut VisualTestContext| {
        theme.update(cx, |theme, cx| {
            theme.pretend_that_macos_shows(appearance, cx)
        });
        cx.run_until_parked();
        theme.read_with(cx, |theme, _| theme.colors().clone())
    };
    let dark = pretend(Appearance::Dark, cx);
    setup.use_layout_with(&["main"], cx);
    let shell = setup.fake.newest();
    assert_eq!(
        cx.update(|_, cx| shell.read(cx).colors.background),
        dark.background
    );
    let light = pretend(Appearance::Light, cx);
    assert_ne!(light.background, dark.background);
    let colors = cx.update(|_, cx| shell.read(cx).colors);
    assert_eq!(colors.background, light.background);
    assert_eq!(colors.foreground, light.foreground);
    assert_eq!(colors.numbered, light.list_terminal_colors());
}

#[gpui::test]
fn shift_enter_and_shift_tab_reach_the_shell_without_their_text(cx: &mut TestAppContext) {
    let (setup, cx) = open(cx);
    setup.use_layout_with(&["main"], cx);
    setup.give_keyboard_to("main", cx).unwrap();
    cx.simulate_keystrokes("enter shift-enter shift-tab ctrl-r");
    let keys = cx.update(|_, cx| setup.fake.newest().read(cx).keys.clone());
    assert_eq!(
        keys,
        [
            "enter \"\\n\"",
            "shift-enter with no text",
            "shift-tab with no text",
            "ctrl-r with no text",
        ]
    );
}

#[gpui::test]
fn no_shell_starts_until_you_allow_terminals_and_none_runs_once_you_take_it_back(
    cx: &mut TestAppContext,
) {
    let (setup, cx) = open_in(TemporaryFolder::new(), cx);
    setup.use_layout_with(&["main", "second"], cx);
    assert_eq!(setup.fake.count(), 0);
    assert!(
        cx.debug_bounds(place_of_terminal::TURN_ON_TERMINALS)
            .is_some()
    );
    let scripts = fs::read_dir(setup.folder_of_start_scripts());
    assert_eq!(scripts.map(|scripts| scripts.count()).unwrap_or(0), 0);
    // Nothing is wrong.
    assert!(
        !setup.report(cx).contains("terminal"),
        "{}",
        setup.report(cx)
    );
    setup.give_keyboard_to("main", cx).unwrap();
    assert_eq!(setup.fake.count(), 0);

    let button = cx
        .debug_bounds(place_of_terminal::TURN_ON_TERMINALS)
        .unwrap();
    cx.simulate_click(button.center(), gpui::Modifiers::none());
    cx.run_until_parked();
    assert_eq!(setup.fake.count(), 2, "both start");
    assert!(
        cx.debug_bounds(place_of_terminal::TURN_ON_TERMINALS)
            .is_none()
    );
    let written = setup.folder.read("permissions.json");
    assert!(written.contains("\"allowTerminals\": true"), "{written}");
    let shells = setup.fake.shells.borrow().clone();
    let with_keyboard = cx.update(|window, cx| {
        let shells = shells.iter();
        shells
            .filter(|shell| shell.state.read(cx).focus_handle(cx).is_focused(window))
            .count()
    });
    assert_eq!(with_keyboard, 1, "the one whose button was pressed");

    let permissions = setup.host.read_with(cx, |host, _| host.permissions.clone());
    permissions
        .update(cx, |permissions, cx| {
            permissions.set_allows_terminals(false, cx)
        })
        .unwrap();
    cx.run_until_parked();
    assert_eq!(setup.fake.count_kept(), 0, "every shell ends at once");
    assert!(
        cx.debug_bounds(place_of_terminal::TURN_ON_TERMINALS)
            .is_some()
    );
    permissions
        .update(cx, |permissions, cx| {
            permissions.set_allows_terminals(true, cx)
        })
        .unwrap();
    cx.run_until_parked();
    assert_eq!(setup.fake.count_kept(), 2);
}

fn allow(setup: &Setup, site: &str, how_long: crate::permissions::HowLong, cx: &mut VisualTestContext) {
    let permissions = setup.host.read_with(cx, |host, _| host.permissions.clone());
    let terminal = crate::permissions::TerminalOfConfig {
        config: "work".into(),
        terminal_id: "main".into(),
    };
    let pattern = Permissions::check_pattern_for_terminal(site).unwrap();
    permissions.update(cx, |permissions, cx| {
        let allowed = permissions.allow_site_for_terminal(&terminal, &pattern, how_long, cx);
        assert_eq!(allowed.problem_writing_it, None);
    });
    cx.run_until_parked();
}

fn text_of_bar(cx: &mut VisualTestContext) -> Vec<String> {
    let mut seen = Vec::new();
    for site in ["https://github.com/*", "http://localhost/*"] {
        let selector: &'static str = format!("site {site} of terminal main").leak();
        if cx.debug_bounds(selector).is_some() {
            seen.push(site.to_string());
        }
    }
    seen
}

#[gpui::test]
fn the_bar_shows_the_sites_of_the_terminal_and_the_cross_removes_them(cx: &mut TestAppContext) {
    use crate::permissions::HowLong;
    let (setup, cx) = open(cx);
    setup.use_layout_with(&["main", "second"], cx);
    let bar = cx.debug_bounds("sites of terminal main").unwrap();
    let shell = cx.debug_bounds("fake shell").unwrap();
    assert!(shell.top() >= bar.bottom(), "{bar:?} {shell:?}");
    let place = cx.debug_bounds("terminal main").unwrap();
    assert_eq!(shell.bottom(), place.bottom());
    assert!(text_of_bar(cx).is_empty());
    assert!(cx.debug_bounds("icon of the connections of terminal main").is_some());
    assert!(cx.debug_bounds("no connections of terminal main").is_some());

    allow(&setup, "https://github.com/*", HowLong::Always, cx);
    allow(&setup, "http://localhost/*", HowLong::ForAWhile, cx);
    assert_eq!(text_of_bar(cx), ["https://github.com/*", "http://localhost/*"]);
    assert!(cx.debug_bounds("site https://github.com/* of terminal second").is_none());
    assert!(cx.debug_bounds("no connections of terminal main").is_none());
    assert!(cx.debug_bounds("icon of the connections of terminal main").is_some());
    // The bar was as high with its words, so the shell doesn't move.
    let bar_with_sites = cx.debug_bounds("sites of terminal main").unwrap();
    assert_eq!(bar_with_sites.size.height, bar.size.height);
    assert_eq!(cx.debug_bounds("fake shell").unwrap().top(), shell.top());

    // It goes from the bar when its 5 minutes are over.
    cx.executor().advance_clock(Duration::from_secs(4 * 60 + 30));
    cx.run_until_parked();
    assert_eq!(text_of_bar(cx).len(), 2);
    cx.executor().advance_clock(Duration::from_secs(31));
    cx.run_until_parked();
    assert_eq!(text_of_bar(cx), ["https://github.com/*"]);

    let cross = cx
        .debug_bounds("remove site https://github.com/* of terminal main")
        .unwrap();
    cx.simulate_click(cross.center(), gpui::Modifiers::none());
    cx.run_until_parked();
    assert!(text_of_bar(cx).is_empty());
    assert!(cx.debug_bounds("sites of terminal main").is_some());
}

#[gpui::test]
fn the_bar_counts_down_the_minutes(cx: &mut TestAppContext) {
    use crate::permissions::HowLong;
    let (setup, cx) = open(cx);
    setup.use_layout_with(&["main"], cx);
    allow(&setup, "http://localhost/*", HowLong::ForAWhile, cx);
    let terminals = setup.terminals(cx);
    let place = terminals.read_with(cx, |terminals, _| terminals.places["main"].clone());
    let renders = std::rc::Rc::new(std::cell::Cell::new(0));
    let counted = renders.clone();
    cx.update(|_, cx| {
        cx.observe(&place, move |_, _| counted.set(counted.get() + 1))
            .detach()
    });
    cx.executor().advance_clock(Duration::from_secs(59));
    cx.run_until_parked();
    assert_eq!(renders.get(), 0, "nothing changes within the minute");
    cx.executor().advance_clock(Duration::from_secs(2));
    cx.run_until_parked();
    assert_eq!(renders.get(), 1, "once the minute is over");
}
