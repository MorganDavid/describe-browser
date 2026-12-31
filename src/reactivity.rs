//! How a change reaches whatever depends on it. Every read of shared data goes
//! through [`read`] and every change through [`publish`], each with a precise
//! key. This file doesn't know who listens or what they do about a change.
//!
//! Every listener hears about every change. One that only cares about what some
//! code read can find that out with [`note_what_is_read`]. See plans/09-reactivity.md.

use crate::tabs::TabId;
use gpui::{App, Global};
use std::{cell::RefCell, collections::HashSet, rc::Rc};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    /// Changes when a tab opens, closes or changes in any way.
    Tabs,
    /// Changes when this tab does.
    Tab(TabId),
    /// Changes when a different tab is showing.
    ShownTab,
    /// Changes when another tab is in front, the one that shortcuts are about.
    TabInFront,
    /// Changes when any colour or the font does, or the window goes from light to dark.
    Theme,
    /// Changes when a mod was added or removed, is called or described
    /// differently, or may do other things.
    InstalledMods,
    /// Changes when the icon of any page does, or is on its way.
    SiteIcons,
    /// Changes when a file in `images/` of the config does.
    ConfigImages,
    /// Changes when an image from a website arrives, fails or is forgotten. Mods draw again for
    /// it without running, because they mustn't know.
    ImagesFromWebsites,
    /// Changes when a download starts, goes on or ends. At most twice a second for progress.
    Downloads,
    /// Changes when `layout.json` is used again, or a panel is hidden or shown.
    Layout,
    /// Changes when the window goes in or out of full screen.
    FullScreen,
    /// Changes when another version of this data mod starts, or it stops.
    DataMod(Rc<str>),
    /// Changes when one query of a data mod, with these arguments, gives a
    /// different answer.
    DataModResult {
        data_mod: Rc<str>,
        query: Rc<str>,
        /// As JSON, with the names in order.
        arguments: Rc<str>,
    },
}

type ChangeListener = Rc<dyn Fn(Key, &mut App)>;

#[derive(Default)]
struct ChangeListeners(Vec<ChangeListener>);

impl Global for ChangeListeners {}

/// Calls `listener` after every change, for as long as the app runs.
///
/// It is called in the middle of the update that made the change, so it should
/// only ask for a redraw, and leave reading the new value until then.
pub fn when_something_changes(listener: impl Fn(Key, &mut App) + 'static, cx: &mut App) {
    cx.default_global::<ChangeListeners>()
        .0
        .push(Rc::new(listener));
}

/// The keys that some code has read. Clones share them.
#[derive(Clone, Default)]
pub struct WhatWasRead(Rc<RefCell<HashSet<Key>>>);

impl WhatWasRead {
    pub fn includes(&self, key: &Key) -> bool {
        self.0.borrow().contains(key)
    }

    /// Call this only if all of that code is about to run again. Otherwise it would miss
    /// changes to what it read before.
    pub fn forget_everything(&self) {
        self.0.borrow_mut().clear();
    }
}

thread_local! {
    /// Where [`read`] notes its keys. `None` while nobody wants to know.
    static NOTED_IN: RefCell<Option<WhatWasRead>> = const { RefCell::new(None) };
}

/// Runs `work`, and adds everything that it reads to `what_was_read`. Work inside this
/// work may have its own.
pub fn note_what_is_read<Output>(
    what_was_read: &WhatWasRead,
    work: impl FnOnce() -> Output,
) -> Output {
    /// Goes on with the one before it, even after a panic.
    struct PutBack(Option<WhatWasRead>);
    impl Drop for PutBack {
        fn drop(&mut self) {
            NOTED_IN.set(self.0.take());
        }
    }
    let _put_back = PutBack(NOTED_IN.replace(Some(what_was_read.clone())));
    work()
}

/// Notes that whatever runs now depends on `key`. Outside [`note_what_is_read`] it does
/// nothing.
pub fn read(key: Key) {
    NOTED_IN.with_borrow(|noted_in| {
        if let Some(what_was_read) = noted_in {
            what_was_read.0.borrow_mut().insert(key);
        }
    });
}

/// Says that `key` changed. Call it only if something really did.
pub fn publish(key: Key, cx: &mut App) {
    let listeners = cx.default_global::<ChangeListeners>().0.clone();
    for listener in listeners {
        listener(key.clone(), cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::TestAppContext;
    use std::cell::RefCell;

    #[gpui::test]
    fn every_listener_hears_each_change(cx: &mut TestAppContext) {
        let heard = Rc::new(RefCell::new(Vec::new()));
        cx.update(|cx| {
            publish(Key::Tabs, cx); // Nobody is listening yet.
            for name in ["first", "second"] {
                let heard = heard.clone();
                when_something_changes(move |key, _| heard.borrow_mut().push((name, key)), cx);
            }
            publish(Key::ShownTab, cx);
        });
        assert_eq!(
            *heard.borrow(),
            [("first", Key::ShownTab), ("second", Key::ShownTab)]
        );
    }

    #[test]
    fn only_what_the_work_itself_read_is_noted() {
        let (outer, inner) = (WhatWasRead::default(), WhatWasRead::default());
        read(Key::Theme);
        let answer = note_what_is_read(&outer, || {
            read(Key::Tabs);
            note_what_is_read(&inner, || read(Key::Downloads));
            read(Key::ShownTab);
            "done"
        });
        read(Key::InstalledMods);
        assert_eq!(answer, "done");
        assert_eq!(*outer.0.borrow(), [Key::Tabs, Key::ShownTab].into());
        assert_eq!(*inner.0.borrow(), [Key::Downloads].into());

        // More work adds to it, until someone empties it.
        note_what_is_read(&outer, || read(Key::SiteIcons));
        assert!(outer.includes(&Key::Tabs) && outer.includes(&Key::SiteIcons));
        outer.forget_everything();
        assert!(!outer.includes(&Key::Tabs) && !outer.includes(&Key::SiteIcons));
    }
}
