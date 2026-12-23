//! `ListRow`.

use super::{
    describe_to_mods::{
        component, disabled_method, finish_without_children, method_with_element,
        method_with_switch, method_with_text, on_click_method, read_changes, read_made,
        read_on_click, selected_method,
    },
    icons::find_icon,
};
use gpui::{AnyElement, BoxShadow, MouseButton, SharedString, div, hsla, point, prelude::*, px};
use gpui_component::{ActiveTheme as _, Icon, Sizable as _, Size, spinner::Spinner};
use gpui_shell::{ComponentArgument, ComponentDescriptor, MaterializeRequest, anyhow};

const HEIGHT: f32 = 36.;
const CORNERS: f32 = 10.;
const PADDING_AT_START: f32 = 10.;
/// Less, because buttons have room around their icon already.
const PADDING_AT_END: f32 = 4.;
const GAP: f32 = 10.;
const ICON: f32 = 16.;
const LOADING_CIRCLE: f32 = 14.;

#[derive(Clone)]
struct MadeListRow {
    id: String,
}

#[derive(Clone)]
enum ListRowChange {
    Label(String),
    Icon(SharedString),
    Start(ComponentArgument),
    EndOnHover(ComponentArgument),
    Loading(bool),
}

pub(super) fn describe_list_row() -> ComponentDescriptor {
    component(
        "ListRow",
        "One row of a list, such as a tab or a menu item: \
         `ListRow.new(id).icon(\"folder\").label(name).selected(isOpen).on_click(() => open(id))`. \
         It lights up under the mouse.",
        &["id"],
        |arguments| {
            Ok(MadeListRow {
                id: arguments[0].clone(),
            })
        },
        vec![
            method_with_text(
                "label",
                "The text. It is cut off with … if there is no room.",
                |text| Ok(ListRowChange::Label(text)),
            ),
            method_with_text(
                "icon",
                "A Lucide icon before the label, by its name: `\"folder\"`.",
                |name| Ok(ListRowChange::Icon(find_icon(&name)?)),
            ),
            method_with_element(
                "start",
                "Anything else before the label, such as a picture of 16 × 16.",
                ListRowChange::Start,
            ),
            method_with_element(
                "end_on_hover",
                "Something at the end that shows only while the mouse is over the row, or if it \
                 is selected. Usually `IconButton.new(id, icon).small()`. A click on it isn't a \
                 click on the row.",
                ListRowChange::EndOnHover,
            ),
            method_with_switch(
                "loading",
                "Shows a turning circle after the label. Default: `false`.",
                ListRowChange::Loading,
            ),
            selected_method("Lifts the row, such as the tab on screen. Default: `false`."),
            disabled_method(),
            on_click_method("Called when the row is clicked."),
        ],
        draw_list_row,
    )
}

fn draw_list_row(mut request: MaterializeRequest<'_>) -> anyhow::Result<AnyElement> {
    let MadeListRow { id } = read_made(&request)?;
    let (is_selected, is_disabled) = (request.selected(), request.disabled());
    let group = SharedString::from(format!("row {id}"));
    let mut label = None;
    let mut before = Vec::new();
    let mut after = Vec::new();
    let (muted, accent, background) = request.with_window_app(|_, cx| {
        let theme = cx.theme();
        Ok((theme.muted_foreground, theme.accent, theme.background))
    })?;
    for change in read_changes(&request) {
        match change {
            ListRowChange::Label(text) => label = Some(SharedString::from(text)),
            ListRowChange::Icon(path) => {
                let icon = Icon::empty().path(path).text_color(muted);
                before.push(icon.with_size(Size::Size(px(ICON))).into_any_element());
            }
            ListRowChange::Start(element) => before.push(request.resolve_element(&element)?),
            ListRowChange::Loading(true) => {
                let circle = Spinner::new().color(muted);
                let circle = circle.with_size(Size::Size(px(LOADING_CIRCLE)));
                let circle = div().px(px(7.)).child(circle);
                after.push(
                    circle
                        .debug_selector(|| "loading".into())
                        .into_any_element(),
                );
            }
            ListRowChange::Loading(false) => {}
            ListRowChange::EndOnHover(element) => {
                let element = request.resolve_element(&element)?;
                // It keeps its room, so that the label doesn't move.
                let end = div().id("end").flex_none().child(element);
                // A button in it is deeper, so that has heard of the click by now.
                let end = end
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(|_, _, cx| cx.stop_propagation());
                after.push(match is_selected {
                    true => end.into_any_element(),
                    false => end
                        .opacity(0.)
                        .group_hover(group.clone(), |end| end.opacity(1.))
                        .into_any_element(),
                });
            }
        }
    }
    let row = div()
        .id(SharedString::from(id))
        .group(group)
        .flex()
        .flex_none()
        .items_center()
        .w_full()
        .h(px(HEIGHT))
        .pl(px(PADDING_AT_START))
        .pr(px(PADDING_AT_END))
        .gap(px(GAP))
        .rounded(px(CORNERS))
        .children(before)
        .child(div().flex_1().min_w_0().truncate().children(label))
        .children(after)
        .when(is_selected, |row| {
            row.bg(background).shadow(vec![BoxShadow {
                color: hsla(0., 0., 0., 0.08),
                offset: point(px(0.), px(1.)),
                blur_radius: px(2.),
                spread_radius: px(0.),
                inset: false,
            }])
        })
        .when(!is_selected && !is_disabled, |row| {
            row.hover(|row| row.bg(accent))
        })
        .when(is_disabled, |row| row.opacity(0.5))
        .when_some(
            read_on_click(&request).filter(|_| !is_disabled),
            |row, on_click| row.on_click(on_click),
        );
    finish_without_children(&mut request, row)
}
