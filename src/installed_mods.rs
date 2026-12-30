//! Which mods there are, what they are called, what they do and what they may do. It remembers
//! that, because drawing must not read files. See plans/16-installed-mods-list-plan.md and
//! plans/45-mod-permissions-fetch-and-mod-list-plan.md.

use crate::{
    mod_finder::InstalledMod,
    reactivity::{Key, publish},
};
use gpui::Context;

#[derive(Default)]
pub struct InstalledMods(Vec<InstalledMod>);

impl InstalledMods {
    /// Call this at the start, and when mods may have changed. Tells everyone only if
    /// something is different.
    pub fn set(&mut self, mut mods: Vec<InstalledMod>, cx: &mut Context<Self>) {
        mods.sort_by_cached_key(|it| (it.title.to_lowercase(), it.id.clone()));
        if self.0 != mods {
            self.0 = mods;
            publish(Key::InstalledMods, cx);
        }
    }

    /// By title.
    pub fn list(&self) -> &[InstalledMod] {
        &self.0
    }

    /// What to call this mod. Its ID if it isn't installed.
    pub fn title_of<'a>(&'a self, mod_id: &'a str) -> &'a str {
        let found = self.0.iter().find(|it| it.id == mod_id);
        found.map_or(mod_id, |it| &it.title)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reactivity::when_something_changes;
    use gpui::{AppContext as _, TestAppContext};
    use std::{cell::Cell, rc::Rc};

    #[gpui::test]
    fn they_are_listed_by_title_and_only_a_change_is_told(cx: &mut TestAppContext) {
        let describe = |id: &str, title: &str| InstalledMod {
            id: id.into(),
            title: title.into(),
            description: String::new(),
            kind: None,
            is_enabled: true,
            what_it_may_do: None,
        };
        let told = Rc::new(Cell::new(0));
        let installed = cx.new(|_| InstalledMods::default());
        cx.update(|cx| {
            let told = told.clone();
            when_something_changes(move |_, _| told.set(told.get() + 1), cx);
        });
        for (title, times) in [("banana", 1), ("banana", 1), ("cherry", 2)] {
            let mods = vec![describe("a", title), describe("b", "Apple")];
            installed.update(cx, |installed, cx| installed.set(mods, cx));
            assert_eq!(told.get(), times);
        }
        installed.read_with(cx, |installed, _| {
            let ids: Vec<_> = installed.list().iter().map(|it| it.id.as_str()).collect();
            assert_eq!(ids, ["b", "a"]);
            assert_eq!(installed.title_of("a"), "cherry");
            assert_eq!(installed.title_of("gone"), "gone");
        });
    }
}
