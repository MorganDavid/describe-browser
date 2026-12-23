//! `core/panel`: what a view mod can do with the panel that it is in.

use super::{Caller, read_types_inside_module, with_app};
use crate::{
    layout::{PositionOfPanel, WhatIsBeside},
    reactivity::{Key, read},
};
use gpui_shell::{HostError, HostModule, HostObject, HostValue};

const TYPES_FOR_CORE_PANEL: &str = include_str!("../../types/core-panel.d.ts");

pub(super) fn make_core_panel(caller: Caller) -> HostModule {
    HostModule::new("core/panel")
        .declarations(read_types_inside_module(TYPES_FOR_CORE_PANEL))
        .function("getPanelPosition", {
            let caller = caller.clone();
            move |arguments| {
                let options = arguments.get(0);
                let include_hidden = options.and_then(|options| options.get("includeHidden"));
                let include_hidden = include_hidden.and_then(HostValue::as_bool).unwrap_or(false);
                read(Key::Layout);
                let layout = caller.window_layout.upgrade();
                let layout = layout.ok_or_else(|| HostError::new("the browser is closing"))?;
                let panel_id = caller.calling_mod.panel_id.as_deref().unwrap_or_default();
                with_app(|cx| {
                    let layout = layout.read(cx);
                    let position = layout.find_position_of_panel(panel_id, include_hidden);
                    Ok(position.map_or(HostValue::Null, describe_position_of_panel))
                })
            }
        })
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

fn describe_position_of_panel(position: PositionOfPanel) -> HostValue {
    let describe_beside = |beside: Option<WhatIsBeside>| match beside {
        None => HostValue::Null,
        Some(WhatIsBeside::Pages) => "pages".into(),
        Some(WhatIsBeside::Panel(id)) => id.into(),
        Some(WhatIsBeside::Several) => "several".into(),
    };
    match position {
        PositionOfPanel::Docked {
            left,
            right,
            top,
            bottom,
        } => HostObject::new()
            .field("type", "docked")
            .field("left", describe_beside(left))
            .field("right", describe_beside(right))
            .field("top", describe_beside(top))
            .field("bottom", describe_beside(bottom))
            .into(),
        PositionOfPanel::Floating => HostObject::new().field("type", "floating").into(),
        PositionOfPanel::InTab => HostObject::new().field("type", "inTab").into(),
    }
}
