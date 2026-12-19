//! `core/window`: what a view mod may want to know about the window that it is in.

use super::{Caller, read_types_inside_module, with_app};
use crate::reactivity::{Key, read};
use gpui_shell::{HostError, HostModule};

const TYPES_FOR_CORE_WINDOW: &str = include_str!("../../types/core-window.d.ts");

pub(super) fn make_core_window(caller: Caller) -> HostModule {
    HostModule::new("core/window")
        .declarations(read_types_inside_module(TYPES_FOR_CORE_WINDOW))
        .function("isFullScreen", {
            let caller = caller.clone();
            move |_| {
                read(Key::FullScreen);
                let layout = caller.window_layout.upgrade();
                let layout = layout.ok_or_else(|| HostError::new("the browser is closing"))?;
                with_app(|cx| Ok(layout.read(cx).is_full_screen().into()))
            }
        })
        .function("getCornerRadiusOfPages", {
            let caller = caller.clone();
            move |_| {
                read(Key::Layout);
                let layout = caller.window_layout.upgrade();
                let layout = layout.ok_or_else(|| HostError::new("the browser is closing"))?;
                with_app(|cx| Ok(f64::from(layout.read(cx).corner_radius_of_pages()).into()))
            }
        })
}
