//! Which mods there are, what they are called and what they do. It remembers that, because
//! drawing must not read files. See docs/16-installed-mods-list-plan.md.

use crate::{
    mod_finder::{InstalledMod, ModFinder},
    reactivity::{Key, publish},
};
use gpui::Context;

pub struct InstalledMods {
    mods: Vec<InstalledMod>,
    mod_finder: ModFinder,
}

impl InstalledMods {
    /// It has no mods until [`Self::set`].
    pub fn new(mod_finder: ModFinder) -> Self {
        let mods = Vec::new();
        Self { mods, mod_finder }
    }

    /// Call this at the start, and when mods may have changed. Tells everyone only if
    /// something is different.
    pub fn set(&mut self, mut mods: Vec<InstalledMod>, cx: &mut Context<Self>) {
        mods.sort_by_cached_key(|it| (it.title.to_lowercase(), it.id.clone()));
        if self.mods != mods {
            self.mods = mods;
            publish(Key::InstalledMods, cx);
        }
    }

    /// Writes it in the config. The mod starts or stops when live reload sees that, as after
    /// any other change.
    pub fn set_mod_enabled(
        &mut self,
        mod_id: &str,
        is_enabled: bool,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<()> {
        self.mod_finder.set_mod_enabled(mod_id, is_enabled)?;
        let mods = self.mod_finder.describe_installed_mods();
        self.set(mods, cx);
        Ok(())
    }

    /// By title.
    pub fn list(&self) -> &[InstalledMod] {
        &self.mods
    }

    /// What to call this mod. Its ID if it isn't installed.
    pub fn title_of<'a>(&'a self, mod_id: &'a str) -> &'a str {
        let found = self.mods.iter().find(|it| it.id == mod_id);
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
        };
        let finder = ModFinder::new("setup".into(), "app".into());
        let told = Rc::new(Cell::new(0));
        let installed = cx.new(|_| InstalledMods::new(finder));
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
