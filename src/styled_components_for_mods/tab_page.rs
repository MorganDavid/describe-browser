//! `TabPage`: the web page of a tab, wherever a mod draws it.

use super::describe_to_mods::{describe_component_without_id, finish_without_children, read_made};
use crate::{
    browser::{PageOfTabNow, look_up_page_of_tab},
    tabs::TabId,
};
use gpui::{AnyElement, div, prelude::*};
use gpui_component::ActiveTheme as _;
use gpui_shell::{ComponentDescriptor, MaterializeRequest, anyhow};

#[derive(Clone)]
struct MadeTabPage {
    tab: TabId,
}

pub(super) fn describe_tab_page() -> ComponentDescriptor {
    describe_component_without_id(
        "TabPage",
        "The web page of a tab, by its `id`: `TabPage.new(tab.id)`. Draw it anywhere, such as \
         over the shown tab, beside it, or in a floating panel, and give it a size like any \
         `div`. It fills what it is in by itself. A click in it gives it the keyboard and makes \
         its tab the one in front, which shortcuts such as Cmd+W and Cmd+R are about: see \
         `getTabInFront()`. Its corners are square, also with `.rounded()`. The page is above \
         everything drawn before it: it can't fade or turn, but what is drawn after it covers \
         it, so cover it to animate. \
         The tab on screen is in the page area, so here it is an empty box. So is a tab that \
         is unloaded, not loaded yet, or shows a mod, which has no page: `loadTab(id)` or \
         `putTabInFront(id)` loads it. The page isn't unloaded while \
         it is drawn.",
        &["tabId"],
        |arguments| {
            let tab = TabId::from_text(&arguments[0])
                .ok_or_else(|| format!("{:?} isn't the `id` of a tab", arguments[0]))?;
            Ok(MadeTabPage { tab })
        },
        Vec::new(),
        draw_tab_page,
    )
}

fn draw_tab_page(mut request: MaterializeRequest<'_>) -> anyhow::Result<AnyElement> {
    let MadeTabPage { tab } = read_made(&request)?;
    // The page's own background colour is the window's, which only the layout sets.
    let (page, background) = request
        .with_window_app(|_, cx| Ok((look_up_page_of_tab(tab, cx), cx.theme().background)))?;
    let area = div().size_full().overflow_hidden().bg(background);
    let drawn = match page {
        PageOfTabNow::Page(view) => area
            .debug_selector(|| format!("page of tab {tab}"))
            .child(view),
        PageOfTabNow::None => area.debug_selector(|| format!("no page of tab {tab}")),
    };
    finish_without_children(&mut request, drawn)
}
