//! The tab store: the only place that knows which tabs exist. It holds plain
//! data in memory. Live pages are kept apart, in `browser.rs`.

use crate::reactivity::{Key, publish, read};
use gpui::App;
use std::{fmt, time::SystemTime};
use uuid::Uuid;

/// Permanent, and never used for another tab, also after a restart. It is a GUID of
/// version 7, which SQLite stores well. See plans/04-storage-and-data-mods.md#ids.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TabId(Uuid);

impl TabId {
    pub fn new() -> Self {
        Self(Uuid::now_v7())
    }

    /// For an ID that was saved as bytes.
    pub fn from_uuid(id: Uuid) -> Self {
        Self(id)
    }

    pub fn uuid(self) -> Uuid {
        self.0
    }

    /// Understands what [`Self::to_string`] writes. `None` if it can't be an ID.
    pub fn from_text(text: &str) -> Option<Self> {
        Uuid::parse_str(text).ok().map(Self)
    }
}

/// For use outside Rust.
impl fmt::Display for TabId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Live {
    /// The tab is from before the browser was closed, and hasn't been shown since. Its
    /// page loads when it is.
    NotLoadedYet,
    Loading,
    Ready,
    /// Its page was dropped to save memory. Showing the tab brings it back where it was.
    Unloaded,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tab {
    pub id: TabId,
    pub url: String,
    pub title: String,
    pub live: Live,
    /// Whether its page has somewhere to go back to. Not saved, so `false` after a restart.
    pub can_go_back: bool,
    pub can_go_forward: bool,
    /// The certificate of the website, which proves who it is. `None` without one, such as for
    /// `http://` or a mod, and until the page begins to arrive. Not saved, so `None` after a
    /// restart.
    pub certificate: Option<Certificate>,
    pub opened_at: SystemTime,
    /// When the tab was last on screen, set when it appears and again when it
    /// goes. `None` if it never was.
    pub last_viewed_at: Option<SystemTime>,
    /// The tab that this one was opened from. It may have closed since. Not saved, so
    /// `None` after a restart.
    pub opener: Option<TabId>,
    /// A kind that a mod gave the tab, such as "glance", for other mods to read. Users never
    /// see it. The browser doesn't look at it. Not saved, so `None` after a restart.
    pub hidden_tab_kind: Option<String>,
    /// Lists of tabs skip it, as `tab-organizer` decides, such as a glance's tab. Set by a mod.
    /// The browser doesn't look at it. Not saved, so `false` after a restart.
    pub is_left_out_of_tab_lists: bool,
}

/// What a website showed to prove who it is.
#[derive(Clone, Debug, PartialEq)]
pub struct Certificate {
    /// Why it can't be trusted. The page is then the browser's warning, or you went on anyway.
    pub problem: Option<CertificateProblem>,
    /// Who has it, such as `example.com`.
    pub issued_to: String,
    /// Who vouches for it, such as `Let's Encrypt`.
    pub issued_by: String,
    /// The websites that it is for. They may begin with `*.`.
    pub websites: Vec<String>,
    pub valid_from: Option<SystemTime>,
    pub valid_until: Option<SystemTime>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CertificateProblem {
    Expired,
    NotYetValid,
    /// It is for other websites.
    WrongWebsite,
    /// Nobody that macOS trusts vouches for it, such as when the website made it itself.
    NotTrusted,
    /// Whoever gave it took it back.
    Revoked,
    /// It breaks another rule of macOS.
    Other,
}

/// What a tab has in it, which follows from its address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShownInTab<'a> {
    WebPage,
    /// A view mod, by its ID. Nobody has looked at whether there is one.
    Mod(&'a str),
}

impl<'a> ShownInTab<'a> {
    /// The only code that understands `mod://bookmarks-page`.
    pub fn at_address(url: &'a str) -> Self {
        const START: &str = "mod://";
        match url.split_at_checked(START.len()) {
            Some((start, mod_id)) if start.eq_ignore_ascii_case(START) => Self::Mod(mod_id),
            _ => Self::WebPage,
        }
    }
}

impl Tab {
    pub fn shows(&self) -> ShownInTab<'_> {
        ShownInTab::at_address(&self.url)
    }
}

/// Tabs are kept in the order they were opened.
#[derive(Default)]
pub struct TabStore {
    tabs: Vec<Tab>,
    shown: Option<TabId>,
    /// `None` while it is the shown tab, which it usually is.
    in_front: Option<TabId>,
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

    /// The tab whose page has the keyboard, or had it last: shortcuts such as Cmd+R are about
    /// it. Usually the shown tab. Another one only while a mod draws its page, such as in a
    /// box over the page or beside another page, and someone clicked in it.
    pub fn in_front(&self) -> Option<TabId> {
        read(Key::TabInFront);
        self.in_front.or(self.shown)
    }

    /// `None` makes it the shown tab again. Does nothing for a tab that isn't open.
    pub fn put_in_front(&mut self, id: Option<TabId>, cx: &mut App) {
        let id = id.filter(|id| self.tabs.iter().any(|tab| tab.id == *id));
        let id = id.filter(|id| Some(*id) != self.shown);
        if self.in_front != id {
            self.in_front = id;
            publish(Key::TabInFront, cx);
        }
    }

    /// Adds a tab without showing it.
    pub fn add(
        &mut self,
        id: TabId,
        url: String,
        opener: Option<TabId>,
        hidden_tab_kind: Option<String>,
        is_left_out_of_tab_lists: bool,
        cx: &mut App,
    ) {
        self.tabs.push(Tab {
            id,
            url,
            title: String::new(),
            live: Live::Loading,
            can_go_back: false,
            can_go_forward: false,
            certificate: None,
            opened_at: SystemTime::now(),
            last_viewed_at: None,
            opener,
            hidden_tab_kind,
            is_left_out_of_tab_lists,
        });
        publish(Key::Tab(id), cx);
        publish(Key::Tabs, cx);
    }

    /// Puts back tabs from before the browser was closed, without showing one.
    pub fn restore(&mut self, tabs: Vec<Tab>, cx: &mut App) {
        self.tabs = tabs;
        publish(Key::Tabs, cx);
    }

    /// Removes a tab, and returns it as it was. If it was showing, nothing is showing
    /// afterwards.
    pub fn remove(&mut self, id: TabId, cx: &mut App) -> Option<Tab> {
        if self.shown == Some(id) {
            self.show(None, cx);
        }
        if self.in_front == Some(id) {
            self.put_in_front(None, cx);
        }
        let index = self.tabs.iter().position(|tab| tab.id == id)?;
        let removed = self.tabs.remove(index);
        publish(Key::Tab(id), cx);
        publish(Key::Tabs, cx);
        Some(removed)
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
        // Showing a tab brings it to the front, also from behind another.
        self.in_front = None;
        publish(Key::TabInFront, cx);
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

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::TestAppContext;

    #[gpui::test]
    fn the_tab_in_front_is_the_shown_one_until_another_is_put_there(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let mut tabs = TabStore::default();
            let (behind, over, other) = (TabId::new(), TabId::new(), TabId::new());
            for id in [behind, over, other] {
                tabs.add(id, "https://example.com".into(), None, None, false, cx);
            }
            assert_eq!(tabs.in_front(), None);
            tabs.show(Some(behind), cx);
            assert_eq!(tabs.in_front(), Some(behind));

            tabs.put_in_front(Some(over), cx);
            assert_eq!(tabs.in_front(), Some(over));
            assert_eq!(tabs.shown(), Some(behind));

            // A tab that isn't open can't be in front.
            tabs.put_in_front(Some(TabId::new()), cx);
            assert_eq!(tabs.in_front(), Some(behind));

            tabs.put_in_front(Some(over), cx);
            tabs.remove(over, cx);
            assert_eq!(tabs.in_front(), Some(behind));

            tabs.put_in_front(Some(other), cx);
            tabs.show(Some(behind), cx);
            assert_eq!(
                tabs.in_front(),
                Some(other),
                "showing the shown tab again changes nothing"
            );
            tabs.show(Some(other), cx);
            assert_eq!(tabs.in_front(), Some(other));
            tabs.put_in_front(Some(behind), cx);
            tabs.show(Some(behind), cx);
            assert_eq!(tabs.in_front(), Some(behind));
        });
    }

    #[test]
    fn the_address_says_what_a_tab_shows() {
        for (url, shows) in [
            ("mod://bookmarks-page", ShownInTab::Mod("bookmarks-page")),
            ("MOD://Bookmarks", ShownInTab::Mod("Bookmarks")),
            ("mod://", ShownInTab::Mod("")),
            ("mod:bookmarks-page", ShownInTab::WebPage),
            ("https://example.com/?mod://a", ShownInTab::WebPage),
            ("mod:/é", ShownInTab::WebPage),
            ("", ShownInTab::WebPage),
        ] {
            assert_eq!(ShownInTab::at_address(url), shows, "{url}");
        }
    }
}
