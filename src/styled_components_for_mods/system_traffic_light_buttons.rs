//! `SystemTrafficLightButtons`: where the red, yellow and green buttons of macOS go.

use super::describe_to_mods::{describe_component_without_id, finish_without_children};
use crate::{
    mod_runtime::note_system_traffic_light_buttons_of_the_mod_that_draws,
    reactivity::{Key, read},
};
use gpui::{AnyElement, Pixels, canvas, div, prelude::*, px};
use gpui_shell::{ComponentDescriptor, MaterializeRequest, anyhow};

/// The three buttons together. macOS decides their size, and the space between them.
const WIDTH_OF_SYSTEM_TRAFFIC_LIGHT_BUTTONS: Pixels = px(60.);
const HEIGHT_OF_SYSTEM_TRAFFIC_LIGHT_BUTTONS: Pixels = px(14.);

#[derive(Clone)]
struct MadeSystemTrafficLightButtons;

pub(super) fn describe_system_traffic_light_buttons() -> ComponentDescriptor {
    describe_component_without_id(
        "SystemTrafficLightButtons",
        "The red, yellow and green buttons of macOS, which close, minimize and zoom the window, \
         go where this is: `SystemTrafficLightButtons.new()`. Also called the traffic lights, \
         window controls, close, minimize and zoom buttons (Apple's guidelines), or \
         `standardWindowButton`, `closeButton`, `miniaturizeButton` and `zoomButton` (AppKit). \
         Every config needs it in one view mod, usually first in the top row of the sidebar or \
         of the bar at the top. Otherwise the window has none, and `check` says so. macOS draws \
         them and gets their clicks: this only takes up their space, 60 × 14 pixels, and draws \
         nothing. Give the row around it some space, such as `.px(13)` and a height of 44. In \
         full screen it takes no space, because macOS shows its own buttons at the top of the \
         screen. While the mod isn't on screen, such as in a hidden sidebar, the buttons are \
         hidden too. If two mods have it, the first in the layout wins.",
        &[],
        |_| Ok(MadeSystemTrafficLightButtons),
        Vec::new(),
        draw_system_traffic_light_buttons,
    )
}

fn draw_system_traffic_light_buttons(
    mut request: MaterializeRequest<'_>,
) -> anyhow::Result<AnyElement> {
    // So that the mod draws again when the window goes in or out of full screen.
    read(Key::FullScreen);
    let is_full_screen = request.with_window_app(|window, _| Ok(window.is_fullscreen()))?;
    let space = div()
        .debug_selector(|| "system traffic light buttons".into())
        .flex_none();
    if is_full_screen {
        return finish_without_children(&mut request, space.size_0());
    }
    let tell_where_it_is = |bounds, window: &mut gpui::Window, _: &mut gpui::App| {
        // Scrolled out of sight, or out of the area the mod draws in.
        if window.content_mask().bounds.intersects(&bounds) {
            note_system_traffic_light_buttons_of_the_mod_that_draws(bounds);
        }
    };
    let space = space
        .w(WIDTH_OF_SYSTEM_TRAFFIC_LIGHT_BUTTONS)
        .h(HEIGHT_OF_SYSTEM_TRAFFIC_LIGHT_BUTTONS)
        .child(canvas(tell_where_it_is, |_, _, _, _| {}).size_full());
    finish_without_children(&mut request, space)
}
