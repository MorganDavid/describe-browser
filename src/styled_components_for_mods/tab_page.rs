//! `TabPage`: the web page of a tab, wherever a mod draws it.

use super::describe_to_mods::{describe_component_without_id, read_made};
use crate::{
    browser::{PageOfTabNow, look_up_page_of_tab, set_corner_radius_of_page_of_tab},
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
         `getTabInFront()`. Its corners are those of the page area in `layout.json`, unless you \
         give it others with `.rounded(12)`, which you may change at each `render()`. The page \
         is above everything drawn before it: it can't fade or turn, but what is drawn after it \
         covers it, so cover it to animate. \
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
    anyhow::ensure!(
        request.children_len() == 0,
        "nothing can be put in a TabPage, so `child` doesn't work"
    );
    let style = request.take_style();
    // Only one radius, because macOS rounds the four corners of a page alike.
    let wanted_radius = style.corner_radii.top_left;
    let (page, background) = request.with_window_app(|window, cx| {
        let background = cx.theme().background;
        let radius = wanted_radius.map(|radius| f64::from(radius.to_pixels(window.rem_size())));
        set_corner_radius_of_page_of_tab(tab, radius, cx);
        let page = look_up_page_of_tab(tab, cx);
        if let PageOfTabNow::Page(view) = &page {
            // What shows beside it for a moment while it moves or grows.
            view.set_background(background, cx);
        }
        Ok((page, background))
    })?;
    let mut area = div().size_full().overflow_hidden().bg(background);
    area.style().refine(&style);
    let drawn = match page {
        PageOfTabNow::Page(view) => area
            .debug_selector(|| format!("page of tab {tab}"))
            .child(view),
        PageOfTabNow::None => area.debug_selector(|| format!("no page of tab {tab}")),
    };
    Ok(drawn.into_any_element())
}
