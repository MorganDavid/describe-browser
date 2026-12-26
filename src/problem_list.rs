//! Everything that is wrong now, in one list: errors, which mean that something
//! doesn't work, and warnings, which mean that something was ignored. The window draws from it, so
//! whoever asks for the list gets at least what you see. It doesn't know what a
//! mod or a layout is, only which of them a problem is about.

use gpui::Context;
use std::{
    collections::{BTreeMap, VecDeque},
    path::PathBuf,
};

const MOST_MESSAGES: usize = 30;
/// For each mod. The first ones usually explain the rest.
const MOST_OTHER_PROBLEMS: usize = 10;

/// What a problem is about, in the order of the list.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum About {
    /// Which config runs, and `settings.json` as far as it chooses one. The report starts with
    /// the config, from its `running_from`.
    Config,
    /// The types that `check` and editors use. Only the report has these, because
    /// the browser works without them.
    Types,
    /// What is saved on disk. Whoever lists a problem with it must have set a load
    /// result first, like for everything else.
    Storage,
    /// `settings.json` and the themes.
    Theme,
    /// `shortcuts.json`, and actions that a shortcut couldn't run.
    Shortcuts,
    Layout,
    /// Whether a view mod places the red, yellow and green buttons of macOS.
    SystemTrafficLightButtons,
    /// The items that the layout adds to the menu bar, and actions that one couldn't run.
    Menu,
    /// What `settings.json` says about site mods.
    SiteModSettings,
    /// What `settings.json` says about unloading tabs.
    TabSettings,
    /// The data mod with this ID. It has no panel, so only the report has these.
    DataMod(String),
    /// The site mod with this ID. Only the report has these, because site mods show
    /// nothing in the window.
    SiteMod(String),
    /// The mod in the panel with this ID.
    Panel(String),
    /// Shells that couldn't start in terminals.
    Terminals,
}

/// How it went the last time something was loaded.
#[derive(Default)]
pub struct LoadResult {
    /// Put before each problem, such as the mod's name.
    pub name: String,
    /// Why files were refused. Empty if all is well.
    pub problems: Vec<String>,
    /// What is used because of those problems.
    pub used_instead: Option<String>,
    /// About things that were ignored.
    pub warnings: Vec<String>,
    /// Whether something else runs now. If so, what went wrong while the one
    /// before it ran no longer matters.
    pub is_new_version: bool,
    /// Where what runs now came from, if anything does.
    pub running_from: Option<String>,
}

/// The whole list, written for a terminal.
pub struct Report {
    pub text: String,
    /// Warnings don't count.
    pub has_errors: bool,
}

type PrintLine = Box<dyn Fn(&str)>;

/// Tell the views that show it with `cx.observe`.
pub struct ProblemList {
    entries: BTreeMap<About, Entry>,
    /// What is special about this whole run, if anything.
    notice: Option<String>,
    /// What mods said lately, oldest first. These aren't problems.
    messages: VecDeque<Message>,
    print: PrintLine,
    /// Where the user's agent works, for [`Self::write_text_for_agent`]. A copy of what
    /// the mod finder knows.
    setup_folder: PathBuf,
}

#[derive(Default)]
struct Entry {
    name: String,
    loading: Vec<String>,
    used_instead: Option<String>,
    warnings: Vec<String>,
    /// About what it does all the time, like `current`.
    current_warnings: Vec<String>,
    current: Vec<String>,
    other: Vec<String>,
    freeze: Option<Freeze>,
    running_from: Option<String>,
}

/// Something took too long and was stopped.
#[derive(Clone, Debug, PartialEq)]
pub struct Freeze {
    /// For the report. The window has no room for this.
    pub details: String,
    /// What the window shows. `None` if it was started again, because then there is
    /// nothing to see.
    pub in_window: Option<String>,
    /// Whether it runs now.
    pub runs_again: bool,
}

struct Message {
    text: String,
    /// How often it came in a row.
    times: usize,
}

impl Entry {
    fn problems(&self) -> impl Iterator<Item = &String> {
        self.loading.iter().chain(&self.current).chain(&self.other)
    }

    fn all_warnings(&self) -> impl Iterator<Item = &String> {
        self.warnings.iter().chain(&self.current_warnings)
    }

    /// `freeze` is what to say about that.
    fn text(&self, freeze: Option<&String>) -> Option<String> {
        let problems = freeze.into_iter().chain(self.problems());
        let mut texts: Vec<_> = problems.map(|problem| self.with_name(problem)).collect();
        if texts.is_empty() {
            return None;
        }
        // It is about the problems with loading.
        if !self.loading.is_empty() {
            texts.extend(self.used_instead.clone());
        }
        Some(texts.join("\n\n"))
    }

    fn with_name(&self, text: &str) -> String {
        match self.name.is_empty() {
            true => text.into(),
            false => format!("{}: {text}", self.name),
        }
    }
}

impl ProblemList {
    /// `print` hears about every problem once, when it is new.
    pub fn new(setup_folder: PathBuf, print: impl Fn(&str) + 'static) -> Self {
        Self {
            entries: BTreeMap::new(),
            notice: None,
            messages: VecDeque::new(),
            print: Box::new(print),
            setup_folder,
        }
    }

    /// Says this in the window and the report for as long as the browser runs. It
    /// isn't a problem.
    pub fn set_notice(&mut self, notice: String, cx: &mut Context<Self>) {
        (self.print)(&notice);
        self.notice = Some(notice);
        cx.notify();
    }

    /// Takes back what [`Self::set_notice`] said.
    pub fn clear_notice(&mut self, cx: &mut Context<Self>) {
        self.notice = None;
        cx.notify();
    }

    pub fn notice(&self) -> Option<&str> {
        self.notice.as_deref()
    }

    /// Replaces what was known about loading this.
    pub fn set_load_result(&mut self, about: About, result: LoadResult, cx: &mut Context<Self>) {
        let entry = self.entries.entry(about).or_default();
        let LoadResult {
            name,
            problems,
            used_instead,
            warnings,
            is_new_version,
            running_from,
        } = result;
        entry.name = name;
        let has_news = print_new_ones(&self.print, entry, &entry.loading, &problems);
        if has_news && let Some(used_instead) = &used_instead {
            (self.print)(&entry.with_name(used_instead));
        }
        print_new_ones(&self.print, entry, &entry.warnings, &warnings);
        entry.loading = problems;
        entry.used_instead = used_instead;
        entry.warnings = warnings;
        entry.running_from = running_from;
        if is_new_version {
            entry.current.clear();
            entry.current_warnings.clear();
            entry.other.clear();
            entry.freeze = None;
        }
        cx.notify();
    }

    /// Replaces what was known about this taking too long. It stays until a new
    /// version runs, so when it is started again, call this afterwards.
    pub fn set_freeze(&mut self, about: About, freeze: Freeze, cx: &mut Context<Self>) {
        let Some(entry) = self.entries.get_mut(&about) else {
            return;
        };
        (self.print)(&entry.with_name(&freeze.details));
        if !freeze.runs_again {
            entry.running_from = None;
        }
        entry.freeze = Some(freeze);
        cx.notify();
    }

    /// Drops everything about something that has gone.
    pub fn forget(&mut self, about: &About, cx: &mut Context<Self>) {
        self.entries.remove(about);
        cx.notify();
    }

    /// Replaces what is wrong with what this does all the time: drawing, or a data
    /// mod's queries. Cheap if nothing changed, so it can be called after every
    /// frame.
    pub fn set_current_problems(
        &mut self,
        about: About,
        problems: Vec<String>,
        cx: &mut Context<Self>,
    ) {
        let Some(entry) = self.entries.get_mut(&about) else {
            return;
        };
        if entry.current != problems {
            print_new_ones(&self.print, entry, &entry.current, &problems);
            entry.current = problems;
            cx.notify();
        }
    }

    /// Like [`Self::set_current_problems`], for what looks like a mistake but works. Only
    /// the report has these.
    pub fn set_current_warnings(&mut self, about: &About, warnings: Vec<String>) {
        if let Some(entry) = self.entries.get_mut(about)
            && entry.current_warnings != warnings
        {
            print_new_ones(&self.print, entry, &entry.current_warnings, &warnings);
            entry.current_warnings = warnings;
        }
    }

    /// Adds a problem that stays until a new version runs, such as with a click.
    pub fn add_problem(&mut self, about: About, problem: String, cx: &mut Context<Self>) {
        let Some(entry) = self.entries.get_mut(&about) else {
            return;
        };
        if !entry.other.contains(&problem) && entry.other.len() < MOST_OTHER_PROBLEMS {
            (self.print)(&entry.with_name(&problem));
            entry.other.push(problem);
            cx.notify();
        }
    }

    /// Adds something a mod said, which isn't a problem.
    pub fn add_message(&mut self, text: String) {
        (self.print)(&text);
        if let Some(last) = self.messages.back_mut()
            && last.text == text
        {
            last.times += 1;
            return;
        }
        if self.messages.len() == MOST_MESSAGES {
            self.messages.pop_front();
        }
        self.messages.push_back(Message { text, times: 1 });
    }

    /// Everything there is to know, for someone who can't see the window.
    pub fn write_report(&self) -> Report {
        let errors = self.entries.values().filter_map(|entry| {
            let freeze = entry.freeze.as_ref();
            entry.text(freeze.map(|freeze| &freeze.details))
        });
        let errors: Vec<_> = errors.collect();
        let has_errors = !errors.is_empty();
        let has_warnings = self
            .entries
            .values()
            .any(|entry| entry.all_warnings().next().is_some());
        let mut parts = match (has_errors, has_warnings) {
            (true, _) => errors,
            (false, true) => vec!["No errors.".into()],
            (false, false) => vec!["No problems.".into()],
        };
        parts.splice(0..0, self.notice.clone());
        let config = self.entries.get(&About::Config);
        let config = config.and_then(|entry| entry.running_from.as_ref());
        parts.splice(
            0..0,
            config.map(|config| format!("Config in use: {config}.")),
        );
        let mut add_part = |title: &str, lines: Vec<String>| {
            if !lines.is_empty() {
                parts.push(format!("{title}\n  {}", lines.join("\n  ")));
            }
        };
        let entries = || self.entries.iter();
        let warnings = entries()
            .flat_map(|(_, entry)| entry.all_warnings().map(|warning| entry.with_name(warning)));
        add_part("Warnings:", warnings.collect());
        let running = entries().filter_map(|(about, entry)| {
            let name = match about {
                About::Config
                | About::Types
                | About::Storage
                | About::Theme
                | About::Shortcuts
                | About::Menu
                | About::SystemTrafficLightButtons
                | About::SiteModSettings
                | About::TabSettings
                | About::Terminals => return None,
                About::Layout => "layout".into(),
                About::DataMod(data_mod) => format!("{data_mod} (data mod)"),
                About::SiteMod(site_mod) => format!("{site_mod} (site mod)"),
                About::Panel(panel) if *panel == entry.name => panel.clone(),
                About::Panel(panel) => format!("{} (in the panel \"{panel}\")", entry.name),
            };
            let running_from = entry.running_from.as_deref().unwrap_or("nothing");
            Some(format!("{name}: {running_from}"))
        });
        add_part("Running now:", running.collect());
        let messages = self.messages.iter().map(|message| match message.times {
            1 => message.text.clone(),
            times => format!("{} ({times} times)", message.text),
        });
        add_part(
            "Recent messages from mods, which aren't errors, oldest first:",
            messages.collect(),
        );
        Report {
            text: parts.join("\n\n"),
            has_errors,
        }
    }

    /// What the button beside an error copies, for the user to paste to their agent: the
    /// error they saw, where the setup folder is, and the whole report.
    pub fn write_text_for_agent(&self, shown_error: &str) -> String {
        let setup_folder = self.setup_folder.display();
        format!(
            "My browser, Describe, shows this error. Please fix it.\n\n{shown_error}\n\n\
             My setup folder is {setup_folder}. Read AGENTS.md there first. To see what is wrong \
             after a change, run `check` as SKILL.md there says.\n\n\
             Everything the browser says is wrong now:\n\n{}",
            self.write_report().text
        )
    }

    /// Drops everything about panels that have gone.
    pub fn keep_only_panels(&mut self, keep: impl Fn(&str) -> bool, cx: &mut Context<Self>) {
        self.entries.retain(|about, _| match about {
            About::Panel(panel) => keep(panel),
            _ => true,
        });
        cx.notify();
    }

    /// What to show in the window about data mods that froze. They have no panel, and
    /// the views that use them may not say anything.
    pub fn text_about_frozen_data_mods(&self) -> Option<String> {
        let frozen = self.entries.iter().filter_map(|(about, entry)| {
            let in_window = entry.freeze.as_ref()?.in_window.clone();
            matches!(about, About::DataMod(_)).then_some(in_window?)
        });
        let frozen: Vec<_> = frozen.collect();
        (!frozen.is_empty()).then(|| frozen.join("\n"))
    }

    /// What to show in the window, if anything is wrong.
    pub fn text_about(&self, about: &About) -> Option<String> {
        let entry = self.entries.get(about)?;
        let freeze = entry.freeze.as_ref();
        entry.text(freeze.and_then(|freeze| freeze.in_window.as_ref()))
    }
}

/// Returns whether there were any.
fn print_new_ones(print: &PrintLine, entry: &Entry, old: &[String], new: &[String]) -> bool {
    let mut any = false;
    for problem in new.iter().filter(|problem| !old.contains(problem)) {
        print(&entry.with_name(problem));
        any = true;
    }
    any
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Entity, TestAppContext, prelude::*};
    use std::{cell::RefCell, rc::Rc};

    fn new_list(cx: &mut TestAppContext) -> (Entity<ProblemList>, Rc<RefCell<Vec<String>>>) {
        let printed = Rc::new(RefCell::new(Vec::new()));
        let heard = printed.clone();
        let print = move |line: &str| heard.borrow_mut().push(line.to_string());
        (
            cx.new(|_| ProblemList::new("/setup".into(), print)),
            printed,
        )
    }

    fn tabs() -> About {
        About::Panel("tabs".into())
    }

    fn failed(problem: &str) -> LoadResult {
        LoadResult {
            name: "tabs".into(),
            problems: vec![problem.into()],
            used_instead: Some("Using another.".into()),
            ..Default::default()
        }
    }

    #[gpui::test]
    fn a_problem_is_printed_once_and_goes_when_it_is_fixed(cx: &mut TestAppContext) {
        let (list, printed) = new_list(cx);
        list.update(cx, |list, cx| {
            assert_eq!(list.text_about(&tabs()), None);
            for _ in 0..2 {
                list.set_load_result(tabs(), failed("oh no"), cx);
                let text = list.text_about(&tabs()).unwrap();
                assert_eq!(text, "tabs: oh no\n\nUsing another.");
            }
            list.set_load_result(tabs(), LoadResult::default(), cx);
            assert_eq!(list.text_about(&tabs()), None);
        });
        assert_eq!(printed.take(), ["tabs: oh no", "tabs: Using another."]);
    }

    #[gpui::test]
    fn only_a_new_version_clears_what_the_old_one_did(cx: &mut TestAppContext) {
        let (list, _) = new_list(cx);
        list.update(cx, |list, cx| {
            list.set_load_result(tabs(), LoadResult::default(), cx);
            list.set_current_problems(tabs(), vec!["can't draw".into()], cx);
            list.set_load_result(tabs(), failed("can't load"), cx);
            let text = list.text_about(&tabs()).unwrap();
            assert!(text.contains("can't load") && text.contains("can't draw"));

            let new_version = LoadResult {
                is_new_version: true,
                ..Default::default()
            };
            list.set_load_result(tabs(), new_version, cx);
            assert_eq!(list.text_about(&tabs()), None);
        });
    }

    #[gpui::test]
    fn the_report_has_everything(cx: &mut TestAppContext) {
        let (list, printed) = new_list(cx);
        list.update(cx, |list, cx| {
            let layout = LoadResult {
                running_from: Some("/layout.json".into()),
                warnings: vec!["odd".into()],
                ..Default::default()
            };
            list.set_load_result(About::Layout, layout, cx);
            for _ in 0..3 {
                list.add_message("tabs info: hello".into());
            }
            let report = list.write_report();
            assert!(!report.has_errors);
            assert_eq!(
                report.text,
                "No errors.\n\nWarnings:\n  odd\n\nRunning now:\n  layout: /layout.json\n\n\
                 Recent messages from mods, which aren't errors, oldest first:\n  \
                 tabs info: hello (3 times)"
            );

            list.set_load_result(tabs(), LoadResult::default(), cx);
            for _ in 0..2 {
                list.add_problem(tabs(), "bad click".into(), cx);
            }
            let report = list.write_report();
            assert!(report.has_errors);
            assert!(report.text.starts_with("bad click\n\nWarnings:"));
            for number in 0..100 {
                list.add_problem(tabs(), format!("{number}"), cx);
                list.add_message(format!("{number}"));
            }
            assert!(list.write_report().text.lines().count() < 80);

            list.set_load_result(tabs(), failed("can't load"), cx);
            assert!(list.text_about(&tabs()).unwrap().contains("bad click"));
            let new_version = LoadResult {
                is_new_version: true,
                ..Default::default()
            };
            list.set_load_result(tabs(), new_version, cx);
            assert!(!list.write_report().has_errors);
        });
        let printed = printed.take();
        let clicks = printed.iter().filter(|line| line.contains("bad click"));
        assert_eq!(clicks.count(), 1);
    }

    #[gpui::test]
    fn the_text_for_an_agent_has_the_error_the_setup_folder_and_the_report(
        cx: &mut TestAppContext,
    ) {
        let (list, _) = new_list(cx);
        list.update(cx, |list, cx| {
            list.set_load_result(tabs(), failed("oh no"), cx);
            let shown = list.text_about(&tabs()).unwrap();
            let text = list.write_text_for_agent(&shown);
            assert!(text.contains("tabs: oh no\n\nUsing another."), "{text}");
            assert!(
                text.contains("My setup folder is /setup. Read AGENTS.md"),
                "{text}"
            );
            assert!(text.ends_with(&list.write_report().text), "{text}");
        });
    }

    #[gpui::test]
    fn a_data_mod_is_in_the_report_whatever_panels_there_are(cx: &mut TestAppContext) {
        let (list, _) = new_list(cx);
        list.update(cx, |list, cx| {
            let running = LoadResult {
                name: "bookmarks".into(),
                running_from: Some("/mods/bookmarks".into()),
                ..Default::default()
            };
            let about = About::DataMod("bookmarks".into());
            list.set_load_result(about.clone(), running, cx);
            list.keep_only_panels(|_| false, cx);
            let report = list.write_report();
            assert!(
                report
                    .text
                    .contains("bookmarks (data mod): /mods/bookmarks")
            );

            list.set_current_problems(about.clone(), vec!["list() failed".into()], cx);
            let report = list.write_report();
            assert!(report.has_errors);
            assert!(report.text.starts_with("bookmarks: list() failed"));
            list.set_current_problems(about, Vec::new(), cx);
            assert!(!list.write_report().has_errors);
        });
    }

    #[gpui::test]
    fn the_window_says_little_about_a_freeze_and_the_report_everything(cx: &mut TestAppContext) {
        let (list, printed) = new_list(cx);
        list.update(cx, |list, cx| {
            let running = || LoadResult {
                name: "tabs".into(),
                running_from: Some("/mods/tabs".into()),
                is_new_version: true,
                ..Default::default()
            };
            list.set_load_result(tabs(), running(), cx);
            let started_again = Freeze {
                details: "it froze at line 2".into(),
                in_window: None,
                runs_again: true,
            };
            list.set_freeze(tabs(), started_again, cx);
            assert_eq!(list.text_about(&tabs()), None);
            let report = list.write_report();
            assert!(report.has_errors);
            assert!(report.text.starts_with("tabs: it froze at line 2"));
            assert!(report.text.contains("tabs: /mods/tabs"));

            let stopped = Freeze {
                details: "it froze at line 3".into(),
                in_window: Some("It froze.".into()),
                runs_again: false,
            };
            list.set_freeze(tabs(), stopped, cx);
            assert_eq!(list.text_about(&tabs()).unwrap(), "tabs: It froze.");
            let text = list.write_report().text;
            assert!(text.starts_with("tabs: it froze at line 3\n"), "{text}");
            assert!(text.contains("tabs: nothing"), "{text}");

            list.set_load_result(tabs(), running(), cx);
            assert!(!list.write_report().has_errors);
            list.forget(&tabs(), cx);
            assert_eq!(list.write_report().text, "No problems.");
        });
        assert_eq!(printed.borrow().len(), 2);
    }

    #[gpui::test]
    fn a_panel_that_has_gone_has_no_problems(cx: &mut TestAppContext) {
        let (list, _) = new_list(cx);
        list.update(cx, |list, cx| {
            list.set_load_result(tabs(), failed("oh no"), cx);
            list.set_load_result(About::Layout, failed("oh no"), cx);
            list.keep_only_panels(|panel| panel != "tabs", cx);
            assert_eq!(list.text_about(&tabs()), None);
            // A late answer from a mod that was stopped.
            list.set_current_problems(tabs(), vec!["can't draw".into()], cx);
            assert_eq!(list.text_about(&tabs()), None);
            assert!(list.text_about(&About::Layout).is_some());
        });
    }
}
