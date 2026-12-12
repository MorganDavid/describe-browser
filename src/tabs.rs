//! The tab store: the only place that knows which tabs exist. It holds plain
//! data in memory. Live pages are kept apart, in `browser.rs`.

use crate::reactivity::{Key, publish, read};
use gpui::App;
use std::{
    sync::atomic::{AtomicU64, Ordering},
    time::SystemTime,
};

/// Permanent, and never used for another tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TabId(u64);

impl TabId {
    pub fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self(NEXT.fetch_add(1, Ordering::Relaxed))
    }

    /// Different for every tab. For telling tabs apart outside Rust.
    pub fn as_number(self) -> u64 {
        self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Live {
    Loading,
    Ready,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tab {
    pub id: TabId,
    pub url: String,
    pub title: String,
    pub live: Live,
    pub opened_at: SystemTime,
    /// When the tab was last on screen, set when it appears and again when it
    /// goes. `None` if it never was.
    pub last_viewed_at: Option<SystemTime>,
}

/// Tabs are kept in the order they were opened.
#[derive(Default)]
pub struct TabStore {
    tabs: Vec<Tab>,
    shown: Option<TabId>,
}

impl TabStore {
    pub fn tabs(&self) -> &[Tab] {
        read(Key::Tabs);
        &self.tabs
    }

    pub fn tab(&self, id: TabId) -> Option<&Tab> {
        read(Key::Tab(id));
        self.tabs.iter().find(|tab| tab.id == id)
    }

    pub fn shown(&self) -> Option<TabId> {
        read(Key::ShownTab);
        self.shown
    }

    /// Adds a tab without showing it.
    pub fn add(&mut self, id: TabId, url: String, cx: &mut App) {
        self.tabs.push(Tab {
            id,
            url,
            title: String::new(),
            live: Live::Loading,
            opened_at: SystemTime::now(),
            last_viewed_at: None,
        });
        publish(Key::Tab(id), cx);
        publish(Key::Tabs, cx);
    }

    /// Removes a tab. If it was showing, nothing is showing afterwards.
    pub fn remove(&mut self, id: TabId, cx: &mut App) {
        if self.shown == Some(id) {
            self.show(None, cx);
        }
        let count = self.tabs.len();
        self.tabs.retain(|tab| tab.id != id);
        if self.tabs.len() != count {
            publish(Key::Tab(id), cx);
            publish(Key::Tabs, cx);
        }
    }

    pub fn show(&mut self, id: Option<TabId>, cx: &mut App) {
        if self.shown == id {
            return;
        }
        let now = SystemTime::now();
        for tab in [self.shown, id].into_iter().flatten() {
            self.update(tab, cx, |tab| tab.last_viewed_at = Some(now));
        }
        self.shown = id;
        publish(Key::ShownTab, cx);
    }

    /// Changes a tab, and publishes only if that made a difference.
    pub fn update(&mut self, id: TabId, cx: &mut App, change: impl FnOnce(&mut Tab)) {
        let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == id) else {
            return;
        };
        let before = tab.clone();
        change(tab);
        if *tab != before {
            publish(Key::Tab(id), cx);
            publish(Key::Tabs, cx);
        }
    }

    pub fn most_recently_viewed(&self) -> Option<TabId> {
        self.tabs()
            .iter()
            .max_by_key(|tab| (tab.last_viewed_at, tab.opened_at))
            .map(|tab| tab.id)
    }
}
