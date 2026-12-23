//! Whether the basics of `configs/default-windows-98/` work. The browser doesn't offer it as a
//! default yet, so here it is a config in the setup folder, as in `edit-defaults/`.

use super::{tests::*, tests_of_test_config::VISITED_PAGE};
use crate::temporary_folder::TemporaryFolder;
use gpui::{TestAppContext, VisualTestContext};
use std::{fs, os::unix::fs::symlink, path::Path};

fn open_default_windows_98(cx: &mut TestAppContext) -> (Setup, &mut VisualTestContext) {
    let folder = TemporaryFolder::new();
    let settings = r#"{ "config": "edit-default-windows-98" }"#;
    folder.write("setup/settings.json", settings);
    let configs = folder.path().join("setup/configs");
    fs::create_dir_all(&configs).unwrap();
    let config = Path::new(env!("CARGO_MANIFEST_DIR")).join("configs/default-windows-98");
    symlink(config, configs.join("edit-default-windows-98")).unwrap();
    open_in(folder, cx)
}

#[gpui::test]
fn the_toolbar_and_the_address_work(cx: &mut TestAppContext) {
    const FAVORITES: &str = "image windows-98/toolbar-grey/favorites.png";
    const ADD_TO_FAVORITES: &str = "image windows-98/toolbar-colour/add-to-favorites.png";
    const FAVORITE: &str = "image windows-98/icons/favorites-16.png";
    const VISITED_ICON: &str = "letter of https://apple.example/visited";
    let (setup, cx) = open_default_windows_98(cx);
    // What you type opens in the blank tab that is there at the start.
    press_keys("cmd-l", cx);
    cx.simulate_input("example.com");
    press_keys("enter", cx);
    let tab = setup.web.open_tabs()[0];
    let last_call = |setup: &Setup| setup.web.calls(tab).last().unwrap().clone();
    assert_eq!(last_call(&setup), "load https://example.com");

    // The button opens a menu that pins the tab, and then lists it.
    setup.web.set_url(tab, VISITED_PAGE, cx);
    setup.web.reach(tab, VISITED_PAGE, cx);
    click(bounds_of(FAVORITES, cx).center(), cx);
    assert!(cx.debug_bounds(FAVORITE).is_none());
    click(bounds_of(ADD_TO_FAVORITES, cx).center(), cx);
    press_keys("cmd-n", cx);
    assert_ne!(setup.find_shown_tab(cx), Some(tab));
    click(bounds_of(FAVORITES, cx).center(), cx);
    click(bounds_of(FAVORITE, cx).center(), cx);
    assert_eq!(setup.find_shown_tab(cx), Some(tab));
    // It isn't opened once more.
    assert_eq!(setup.web.open_tabs(), [tab]);

    // The other tab is blank, and suggests visited pages below the address.
    setup.web.set_url(tab, "https://example.com/", cx);
    press_keys("cmd-n", cx);
    cx.simulate_input("visited");
    cx.run_until_parked();
    click(bounds_of(VISITED_ICON, cx).center(), cx);
    assert_eq!(setup.web.open_tabs().len(), 2);
    assert_eq!(
        address_of_newest_tab(&setup),
        format!("load {VISITED_PAGE}")
    );

    // Also if a picture that was drawn isn't there.
    let (problems, count) = setup.ask_for_problems(cx);
    assert_eq!(count, 0, "{problems}");
}
