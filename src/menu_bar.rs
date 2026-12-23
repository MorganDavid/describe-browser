//! The menu at the top of the screen: what the browser itself offers, which no mod can
//! remove, and what mods add.

use crate::{
    layout::AskAgainWhatModsMayDo, mod_finder::ModFinder, restart::open_again_after_quitting,
};
use gpui::{Action, App, KeyBinding, Menu, MenuItem, OsAction, actions};
use gpui_base::input::{Copy, Cut, Paste, SelectAll};

actions!(
    change_browse,
    [Quit, RestartWithoutYourMods, RestartWithYourMods]
);

/// You chose an item that a mod added.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = change_browse, no_json)]
pub struct RunActionOfDataMod {
    pub data_mod: String,
    pub action: String,
}

/// An item that a mod adds.
#[derive(Clone, Debug, PartialEq)]
pub struct ItemOfMod {
    pub name: String,
    pub runs: RunActionOfDataMod,
}

pub struct MenuBar {
    ignores_your_files: bool,
    items_of_mods: Vec<ItemOfMod>,
}

impl MenuBar {
    pub fn set_up(mod_finder: &ModFinder, cx: &mut App) -> Self {
        cx.on_action(|_: &Quit, cx| cx.quit());
        let setup_folder = mod_finder.setup_folder().to_path_buf();
        let restart = move |without_your_mods, cx: &mut App| match open_again_after_quitting(
            &setup_folder,
            without_your_mods,
        ) {
            Ok(()) => cx.quit(),
            Err(error) => eprintln!("{error:#}"),
        };
        let restart_too = restart.clone();
        cx.on_action(move |_: &RestartWithoutYourMods, cx| restart(true, cx));
        cx.on_action(move |_: &RestartWithYourMods, cx| restart_too(false, cx));
        cx.bind_keys([
            KeyBinding::new("cmd-q", Quit, None),
            KeyBinding::new("cmd-x", Cut, None),
            KeyBinding::new("cmd-c", Copy, None),
            KeyBinding::new("cmd-v", Paste, None),
            KeyBinding::new("cmd-a", SelectAll, None),
        ]);
        let this = Self {
            ignores_your_files: mod_finder.ignores_your_files(),
            items_of_mods: Vec::new(),
        };
        this.show(cx);
        this
    }

    /// Replaces what mods added before.
    pub fn set_items_of_mods(&mut self, items: Vec<ItemOfMod>, cx: &mut App) {
        if self.items_of_mods != items {
            self.items_of_mods = items;
            self.show(cx);
        }
    }

    fn show(&self, cx: &mut App) {
        let restart_item = match self.ignores_your_files {
            true => MenuItem::action("Restart With Your Mods", RestartWithYourMods),
            false => MenuItem::action("Restart Without Your Mods", RestartWithoutYourMods),
        };
        let mut menus = vec![
            Menu::new("change-browse").items([
                MenuItem::action("Ask Again What Mods May Do", AskAgainWhatModsMayDo),
                restart_item,
                MenuItem::separator(),
                MenuItem::action("Quit change-browse", Quit),
            ]),
            // macOS sends these to whatever has focus, including the page.
            Menu::new("Edit").items([
                MenuItem::os_action("Cut", Cut, OsAction::Cut),
                MenuItem::os_action("Copy", Copy, OsAction::Copy),
                MenuItem::os_action("Paste", Paste, OsAction::Paste),
                MenuItem::os_action("Select All", SelectAll, OsAction::SelectAll),
            ]),
        ];
        if !self.items_of_mods.is_empty() {
            // In a menu of their own, so that they can't pass for the browser's.
            let items = self.items_of_mods.iter();
            let items = items.map(|item| MenuItem::action(item.name.clone(), item.runs.clone()));
            menus.push(Menu::new("Mods").items(items));
        }
        cx.set_menus(menus);
    }
}
