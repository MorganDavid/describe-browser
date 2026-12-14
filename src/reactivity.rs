//! How a change reaches whatever depends on it. Every read of shared data goes
//! through [`read`] and every change through [`publish`], each with a precise
//! key. This file doesn't know who listens or what they do about a change.
//!
//! For now every listener hears about every change. Telling only those that
//! read the key later means changing this file and nothing else. See
//! docs/09-reactivity.md.

use crate::tabs::TabId;
use gpui::{App, Global};
use std::rc::Rc;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Key {
    /// Changes when a tab opens, closes or changes in any way.
    Tabs,
    /// Changes when this tab does.
    Tab(TabId),
    /// Changes when a different tab is showing.
    ShownTab,
    /// Changes when any colour or the font does, or the window goes from light to dark.
    Theme,
    /// Changes when a mod was added or removed, or is called or described differently.
    InstalledMods,
    /// Changes when the icon of any page does, or is on its way.
    SiteIcons,
    /// Changes when a download starts, goes on or ends. At most twice a second for progress.
    Downloads,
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

/// Notes that whatever is being drawn depends on `key`.
pub fn read(_key: Key) {}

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
}
