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
         `getTabInFront()`. The page is always square and above everything drawn before it: it \
         can't fade, turn or grow, but what is drawn after it covers it, so cover it to animate. \
         Drawn twice, such as also as the shown tab, it is only where it is drawn first. A tab \
         that is unloaded, not loaded yet, or shows a mod, has no page: then it is an empty \
         box, and `loadTab(id)` or `putTabInFront(id)` loads it. The page isn't unloaded while \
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
    let (page, background) = request.with_window_app(|_, cx| {
        let background = cx.theme().background;
        let page = look_up_page_of_tab(tab, cx);
        if let PageOfTabNow::Page(view) = &page {
            // What shows beside it for a moment while it moves or grows.
            view.set_background(background, cx);
        }
        Ok((page, background))
    })?;
    let area = div().size_full().overflow_hidden().bg(background);
    let drawn = match page {
        PageOfTabNow::Page(view) => area
            .debug_selector(|| format!("page of tab {tab}"))
            .child(view),
        PageOfTabNow::None => area.debug_selector(|| format!("no page of tab {tab}")),
    };
    finish_without_children(&mut request, drawn)
}
