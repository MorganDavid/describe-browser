//! The box and the header of panels that the browser draws around a mod, so that you can
//! close one whose mod is broken. A pane in a split will have a header of the same parts.
//! See plans/16-installed-mods-list-plan.md#one-header-for-floating-and-docked-panels.

use super::{
    buttons::{ICON_BUTTON, make_icon_button},
    icons::find_icon,
};
use gpui::{
    AnyElement, App, Div, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    SharedString, Styled as _, Window, div, px,
};
use gpui_component::ActiveTheme as _;

const HEADER_HEIGHT: f32 = 44.;
/// Between the buttons, and around them.
const GAP: f32 = 2.;
const SPACE_AT_THE_END: f32 = 4.;
const SPACE_BEFORE_TITLE: f32 = 14.;
const PANEL_CORNERS: f32 = 12.;
const PANEL_BORDER: f32 = 1.;

/// A box with a title and ×, and `contents` below. It has no size yet.
pub fn draw_floating_panel(
    title: SharedString,
    contents: impl IntoElement,
    on_close: impl Fn(&mut Window, &mut App) + 'static,
    cx: &App,
) -> Div {
    let theme = cx.theme();
    let title = div()
        .flex_1()
        .min_w_0()
        .pl(px(SPACE_BEFORE_TITLE))
        .font_weight(FontWeight::SEMIBOLD)
        .truncate()
        .child(title);
    let icon = find_icon("x").expect("Lucide has this icon");
    let id = "close floating panel".to_string();
    let close = make_icon_button(id, icon, ICON_BUTTON, Some("Close".into()), cx)
        .on_click(move |_, window, cx| on_close(window, cx));
    let close = div()
        .debug_selector(|| "close floating panel".into())
        .child(close);
    // What is drawn at the corners of a box isn't cut off by them.
    let inner_corners = px(PANEL_CORNERS - PANEL_BORDER);
    div()
        .flex()
        .flex_col()
        .rounded(px(PANEL_CORNERS))
        .border(px(PANEL_BORDER))
        .border_color(theme.border)
        .bg(theme.background)
        .text_color(theme.foreground)
        .shadow_2xl()
        .child(draw_strip(title, [close.into_any_element()], cx).rounded_t(inner_corners))
        .child(
            div()
                .flex_1()
                .min_h_0()
                .overflow_hidden()
                .rounded_b(inner_corners)
                .child(contents),
        )
}

/// What every header has: something at the start, and buttons at the end.
fn draw_strip(
    start: impl IntoElement,
    buttons: impl IntoIterator<Item = AnyElement>,
    cx: &App,
) -> Div {
    div()
        .flex_none()
        .flex()
        .items_center()
        .h(px(HEADER_HEIGHT))
        .gap(px(GAP))
        .pr(px(SPACE_AT_THE_END))
        .bg(cx.theme().background)
        .border_b_1()
        .border_color(cx.theme().border)
        .child(start)
        .children(buttons)
}
