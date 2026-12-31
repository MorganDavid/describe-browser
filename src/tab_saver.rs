//! Keeps the tabs on disk: puts them back when the browser starts, and saves them
//! soon after each change. It owns no tabs, and knows nothing about files.

use crate::{
    browser::Browser,
    reactivity::{Key, when_something_changes},
    storage::{SavedTab, SavedTabs, Storage},
    tabs::{Live, Tab, TabId, TabStore},
};
use gpui::{App, Entity, Task, Window};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

/// A page that loads changes its tab many times. A crash loses at most this much.
const TIME_BEFORE_SAVING: Duration = Duration::from_millis(300);

/// Hears why tabs aren't saved, or `None` once they are.
type TellProblem = Box<dyn Fn(Option<String>, &mut App)>;

pub struct TabSaver {
    /// Held, because the window may have closed when the last change is saved.
    browser: Entity<Browser>,
    storage: Storage,
    tell_problem: TellProblem,
    saved: RefCell<SavedTabs>,
    /// Waits for more changes.
    waiting: RefCell<Option<Task<()>>>,
    /// Set if the saved tabs couldn't be read. Then they must not be replaced.
    is_off: Cell<bool>,
}

impl TabSaver {
    /// Puts the saved tabs in this browser, which must have none, and saves every
    /// change from now on.
    pub fn start(
        browser: Entity<Browser>,
        storage: Storage,
        tell_problem: impl Fn(Option<String>, &mut App) + 'static,
        window: &mut Window,
        cx: &mut App,
    ) -> Rc<Self> {
        let this = Rc::new(Self {
            browser,
            storage,
            tell_problem: Box::new(tell_problem),
            saved: RefCell::default(),
            waiting: RefCell::default(),
            is_off: Cell::default(),
        });
        match this.storage.load_tabs() {
            Ok(saved) => {
                let tabs = saved.tabs.iter().map(restore_tab).collect();
                let shown = saved.shown.map(TabId::from_uuid);
                this.saved.replace(saved);
                this.browser.update(cx, |browser, cx| {
                    browser.restore_tabs(tabs, shown, window, cx);
                });
            }
            Err(error) => {
                this.is_off.set(true);
                let problem = format!(
                    "Could not read your saved tabs: {error}. Your saved tabs are unchanged, but \
                     tabs that you open now are not saved"
                );
                (this.tell_problem)(Some(problem), cx);
            }
        }
        let saver = this.clone();
        let save_soon = move |key, cx: &mut App| match key {
            Key::Tabs | Key::Tab(_) | Key::ShownTab => saver.save_soon(cx),
            Key::DataMod(_)
            | Key::DataModResult { .. }
            | Key::Theme
            | Key::InstalledMods
            | Key::SiteIcons
            | Key::ConfigImages
            | Key::ImagesFromWebsites
            | Key::Downloads
            | Key::Layout
            | Key::FullScreen
            // Not saved: after a restart the shown tab is in front.
            | Key::TabInFront => {}
        };
        when_something_changes(save_soon, cx);
        this
    }

    fn save_soon(self: &Rc<Self>, cx: &mut App) {
        if self.waiting.borrow().is_some() || self.is_off.get() {
            return;
        }
        let this = self.clone();
        let waiting = cx.spawn(async move |cx| {
            cx.background_executor().timer(TIME_BEFORE_SAVING).await;
            // From here, a change needs another save.
            let this_task = this.waiting.take();
            cx.update(|cx| this.save_now(cx));
            drop(this_task);
        });
        self.waiting.replace(Some(waiting));
    }

    /// Asks for a last save. Nobody is left to hear whether it worked.
    pub fn save_before_quitting(&self, cx: &App) {
        self.waiting.take();
        let tabs = describe_tabs(self.browser.read(cx).read_tab_store());
        if !self.is_off.get() && *self.saved.borrow() != tabs {
            drop(self.storage.save_tabs(tabs));
        }
    }

    /// Asks for a save, unless nothing changed that is worth one.
    fn save_now(self: &Rc<Self>, cx: &mut App) {
        let tabs = self.browser.read(cx).read_tab_store();
        let tabs = describe_tabs(tabs);
        if *self.saved.borrow() == tabs {
            return;
        }
        let before = self.saved.replace(tabs.clone());
        let saved = self.storage.save_tabs(tabs);
        let this = self.clone();
        cx.spawn(async move |cx| {
            // Without an answer, the browser is closing.
            let Ok(result) = saved.await else {
                return;
            };
            let problem = result.err().map(|error| {
                // So that the next change tries again, even if it undoes this one.
                this.saved.replace(before);
                format!("Could not save your tabs: {error}")
            });
            cx.update(|cx| (this.tell_problem)(problem, cx));
        })
        .detach();
    }
}

fn describe_tabs(tabs: &TabStore) -> SavedTabs {
    let milliseconds = |time: SystemTime| {
        let since_1970 = time.duration_since(UNIX_EPOCH).unwrap_or_default();
        i64::try_from(since_1970.as_millis()).unwrap_or(i64::MAX)
    };
    let describe = |tab: &Tab| SavedTab {
        id: tab.id.uuid(),
        url: tab.url.clone(),
        title: tab.title.clone(),
        opened_at: milliseconds(tab.opened_at),
        last_viewed_at: tab.last_viewed_at.map(milliseconds),
    };
    SavedTabs {
        tabs: tabs.tabs().iter().map(describe).collect(),
        shown: tabs.shown().map(TabId::uuid),
    }
}

fn restore_tab(saved: &SavedTab) -> Tab {
    let time = |milliseconds: i64| {
        let since_1970 = Duration::from_millis(milliseconds.try_into().unwrap_or(0));
        UNIX_EPOCH + since_1970
    };
    Tab {
        id: TabId::from_uuid(saved.id),
        url: saved.url.clone(),
        title: saved.title.clone(),
        live: Live::NotLoadedYet,
        can_go_back: false,
        can_go_forward: false,
        certificate: None,
        opened_at: time(saved.opened_at),
        last_viewed_at: saved.last_viewed_at.map(time),
        opener: None,
        hidden_tab_kind: None,
        is_left_out_of_tab_lists: false,
    }
}
