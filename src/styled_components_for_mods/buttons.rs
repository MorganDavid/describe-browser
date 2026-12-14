//! `Button` and `IconButton`.

use super::{
    describe_to_mods::{
        describe_component, describe_disabled_method, describe_method, describe_method_with_switch,
        describe_method_with_text, describe_on_click_method, finish_without_children, read_changes,
        read_made, read_on_click,
    },
    icons::find_icon,
    turning_icon::find_angle_of_icon,
};
use gpui::{AnyElement, App, InteractiveElement as _, SharedString, Styled as _, px};
use gpui_component::{
    ActiveTheme as _, Disableable as _, Icon, Sizable as _, Size,
    button::{self, ButtonCustomVariant, ButtonVariants as _},
    tooltip::Tooltip,
};
use gpui_shell::{ComponentDescriptor, MaterializeRequest, anyhow};

const BUTTON_HEIGHT: f32 = 32.;
const BUTTON_PADDING: f32 = 12.;
const BUTTON_CORNERS: f32 = 8.;

/// The side of an `IconButton`, and of its icon.
pub(super) const ICON_BUTTON: (f32, f32) = (36., 18.);
const SMALL_ICON_BUTTON: (f32, f32) = (28., 14.);
/// How much of a button gpui-component fills with its icon.
const SHARE_OF_ICON: f32 = 0.75;

const CALLED_WHEN_CLICKED: &str = "Called when it is clicked, or pressed with Enter or Space.";

#[derive(Clone)]
struct MadeButton {
    id: String,
}

#[derive(Clone)]
enum ButtonChange {
    Label(String),
    Icon(SharedString),
    Primary,
}

pub(super) fn describe_button() -> ComponentDescriptor {
    describe_component(
        "Button",
        "A button with text, in the colours of the theme: \
         `Button.new(\"save\").primary().label(\"Save\").on_click(() => save())`. For only an \
         icon, use `IconButton`.",
        &["id"],
        |arguments| {
            Ok(MadeButton {
                id: arguments[0].clone(),
            })
        },
        vec![
            describe_method_with_text("label", "The text on it.", |text| {
                Ok(ButtonChange::Label(text))
            }),
            describe_method_with_text(
                "icon",
                "A Lucide icon before the text, by its name: `\"plus\"`.",
                |name| Ok(ButtonChange::Icon(find_icon(&name)?)),
            ),
            describe_method(
                "primary",
                "The one main button in a view. It has the bright colour.",
                ButtonChange::Primary,
            ),
            describe_disabled_method(),
            describe_on_click_method(CALLED_WHEN_CLICKED),
        ],
        draw_button,
    )
}

fn draw_button(mut request: MaterializeRequest<'_>) -> anyhow::Result<AnyElement> {
    let MadeButton { id } = read_made(&request)?;
    let mut drawn = button::Button::new(id)
        .secondary()
        .h(px(BUTTON_HEIGHT))
        .px(px(BUTTON_PADDING))
        .rounded(px(BUTTON_CORNERS))
        .disabled(request.disabled());
    for change in read_changes(&request) {
        drawn = match change {
            ButtonChange::Label(text) => drawn.label(text),
            ButtonChange::Icon(path) => drawn.icon(Icon::empty().path(path)),
            ButtonChange::Primary => drawn.primary(),
        };
    }
    if let Some(on_click) = read_on_click(&request) {
        drawn = drawn.on_click(on_click);
    }
    finish_without_children(&mut request, drawn)
}

#[derive(Clone)]
struct MadeIconButton {
    id: String,
    icon: SharedString,
}

#[derive(Clone)]
enum IconButtonChange {
    Small,
    Tooltip(String),
    Turning(bool),
}

pub(super) fn describe_icon_button() -> ComponentDescriptor {
    describe_component(
        "IconButton",
        "A square button with only an icon, by the name that Lucide gives it: \
         `IconButton.new(\"reload\", \"rotate-cw\").tooltip(\"Reload\").on_click(() => reload())`.",
        &["id", "icon"],
        |arguments| {
            Ok(MadeIconButton {
                id: arguments[0].clone(),
                icon: find_icon(&arguments[1])?,
            })
        },
        vec![
            describe_method(
                "small",
                "28 high instead of 36, so that it fits in a `ListRow`.",
                IconButtonChange::Small,
            ),
            describe_method_with_text(
                "tooltip",
                "What it does, in a few words. Shown when the mouse rests on it, and VoiceOver \
                 says it.",
                |text| Ok(IconButtonChange::Tooltip(text)),
            ),
            describe_method_with_switch(
                "turning",
                "Turns the icon round and round, for something that takes a while. With `false` \
                 it finishes its turn, so call it each time you draw: \
                 `.turning(tab.live === \"loading\")`. Use a round icon, such as `rotate-cw`.",
                IconButtonChange::Turning,
            ),
            describe_disabled_method(),
            describe_on_click_method(CALLED_WHEN_CLICKED),
        ],
        draw_icon_button,
    )
}

fn draw_icon_button(mut request: MaterializeRequest<'_>) -> anyhow::Result<AnyElement> {
    let MadeIconButton { id, icon } = read_made(&request)?;
    let mut sizes = ICON_BUTTON;
    let mut tooltip = None;
    let mut should_turn = None;
    for change in read_changes(&request) {
        match change {
            IconButtonChange::Small => sizes = SMALL_ICON_BUTTON,
            IconButtonChange::Tooltip(text) => tooltip = Some(text),
            IconButtonChange::Turning(on) => should_turn = Some(on),
        }
    }
    let mut drawn = request
        .with_window_app(|window, cx| {
            let angle = should_turn.map(|on| find_angle_of_icon(&id, on, window, cx));
            let button = make_icon_button(id, icon.clone(), sizes, tooltip, cx);
            Ok(match angle {
                Some(angle) => button.icon(Icon::empty().path(icon).rotate(angle)),
                None => button,
            })
        })?
        .disabled(request.disabled());
    if let Some(on_click) = read_on_click(&request) {
        drawn = drawn.on_click(on_click);
    }
    finish_without_children(&mut request, drawn)
}

/// The one look of every `IconButton`, in mods and in what the browser draws itself.
pub(super) fn make_icon_button(
    id: String,
    icon: SharedString,
    (side, icon_side): (f32, f32),
    tooltip: Option<String>,
    cx: &App,
) -> button::Button {
    let theme = cx.theme();
    // See-through, so that it can be seen on a panel, a row and a selected row.
    let under_the_mouse = |opacity| theme.foreground.opacity(opacity);
    let look = ButtonCustomVariant::new(cx)
        .foreground(theme.muted_foreground)
        .hover_foreground(theme.foreground)
        .hover(under_the_mouse(0.08))
        .active(under_the_mouse(0.14));
    let mut drawn = button::Button::new(id)
        .custom(look)
        .icon(Icon::empty().path(icon))
        .rounded(px(BUTTON_CORNERS))
        .with_size(Size::Size(px(icon_side / SHARE_OF_ICON)))
        .size(px(side));
    if let Some(text) = tooltip {
        drawn = drawn.accessibility_label(text.clone());
        // Not with gpui-component's own way, which needs its `Root` around the window.
        drawn
            .interactivity()
            .tooltip(move |window, cx| Tooltip::new(text.clone()).build(window, cx));
    }
    drawn
}
