//! `core/panel`: what a view mod can do with the panel that it is in.

use super::{Caller, read_types_inside_module, with_app};
use gpui_shell::{HostModule, HostValue};

const TYPES_FOR_CORE_PANEL: &str = include_str!("../../types/core-panel.d.ts");

pub(super) fn make_core_panel(caller: Caller) -> HostModule {
    HostModule::new("core/panel")
        .declarations(read_types_inside_module(TYPES_FOR_CORE_PANEL))
        .function("closeFloatingPanel", move |_| {
            caller.refuse_while_only_reading("closeFloatingPanel")?;
            let (layout, window) = (caller.window_layout.clone(), caller.window);
            let panel_id = caller.calling_mod.panel_id.clone();
            with_app(|cx| {
                // The mod stops when its panel closes, which can't happen while it runs.
                cx.defer(move |cx| {
                    // Either may have gone, if the window is closing.
                    let close = window.update(cx, |_, window, cx| {
                        layout.update(cx, |layout, cx| {
                            if let Some(panel_id) = &panel_id {
                                layout.close_floating_panel(panel_id, window, cx);
                            }
                        })
                    });
                    close.ok();
                });
                Ok(HostValue::Null)
            })
        })
}
