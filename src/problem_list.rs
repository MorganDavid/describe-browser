//! Everything that is wrong now, in one list. The window draws from it, so
//! whoever asks for the list gets at least what you see. It doesn't know what a
//! mod or a layout is, only which of them a problem is about.

use gpui::Context;
use std::collections::BTreeMap;

/// What a problem is about. The layout comes first in the list.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum About {
    Layout,
    /// The mod in the place with this ID.
    Place(String),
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
}

type PrintLine = Box<dyn Fn(&str)>;

/// Tell the views that show it with `cx.observe`.
pub struct ProblemList {
    entries: BTreeMap<About, Entry>,
    print: PrintLine,
}

#[derive(Default)]
struct Entry {
    name: String,
    loading: Vec<String>,
    used_instead: Option<String>,
    warnings: Vec<String>,
    drawing: Vec<String>,
}

impl Entry {
    fn problems(&self) -> impl Iterator<Item = &String> {
        self.loading.iter().chain(&self.drawing)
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
    pub fn new(print: impl Fn(&str) + 'static) -> Self {
        Self {
            entries: BTreeMap::new(),
            print: Box::new(print),
        }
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
        if is_new_version {
            entry.drawing.clear();
        }
        cx.notify();
    }

    /// Replaces what was known about drawing this. Cheap if nothing changed, so
    /// it can be called after every frame.
    pub fn set_draw_problems(
        &mut self,
        about: About,
        problems: Vec<String>,
        cx: &mut Context<Self>,
    ) {
        let Some(entry) = self.entries.get_mut(&about) else {
            return;
        };
        if entry.drawing != problems {
            print_new_ones(&self.print, entry, &entry.drawing, &problems);
            entry.drawing = problems;
            cx.notify();
        }
    }

    /// Drops everything about places that have gone.
    pub fn keep_only_places(&mut self, keep: impl Fn(&str) -> bool, cx: &mut Context<Self>) {
        self.entries.retain(|about, _| match about {
            About::Layout => true,
            About::Place(place) => keep(place),
        });
        cx.notify();
    }

    /// What to show in the window, if anything is wrong.
    pub fn text_about(&self, about: &About) -> Option<String> {
        let entry = self.entries.get(about)?;
        let mut texts: Vec<_> = entry
            .problems()
            .map(|problem| entry.with_name(problem))
            .collect();
        if texts.is_empty() {
            return None;
        }
        texts.extend(entry.used_instead.clone());
        Some(texts.join("\n\n"))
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
        (cx.new(|_| ProblemList::new(print)), printed)
    }

    fn tabs() -> About {
        About::Place("tabs".into())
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
            list.set_draw_problems(tabs(), vec!["can't draw".into()], cx);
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
    fn a_place_that_has_gone_has_no_problems(cx: &mut TestAppContext) {
        let (list, _) = new_list(cx);
        list.update(cx, |list, cx| {
            list.set_load_result(tabs(), failed("oh no"), cx);
            list.set_load_result(About::Layout, failed("oh no"), cx);
            list.keep_only_places(|place| place != "tabs", cx);
            assert_eq!(list.text_about(&tabs()), None);
            // A late answer from a mod that was stopped.
            list.set_draw_problems(tabs(), vec!["can't draw".into()], cx);
            assert_eq!(list.text_about(&tabs()), None);
            assert!(list.text_about(&About::Layout).is_some());
        });
    }
}
