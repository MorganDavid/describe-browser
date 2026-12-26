//! `core/panel`: what a view mod can do with the panel that it is in.

use super::{Caller, read_types_inside_module, with_app};
use crate::{
    layout::{EdgeOfWindow, EdgesThatCanBeDragged, PositionOfPanel, WhatIsBeside},
    reactivity::{Key, read},
};
use gpui::{point, px};
use gpui_shell::{HostArguments, HostError, HostModule, HostObject, HostValue};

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
        .function("startDraggingEdgeOfPanel", {
            let caller = caller.clone();
            move |arguments| {
                caller.refuse_while_only_reading("startDraggingEdgeOfPanel")?;
                let (edge, pointer, click_count) = read_press_on_edge(arguments)?;
                let (layout, window) = (caller.window_layout.clone(), caller.window);
                let panel_id = caller.calling_mod.panel_id.clone();
                with_app(|cx| {
                    // As for closeFloatingPanel: the layout can't change while the mod runs.
                    cx.defer(move |cx| {
                        let start = window.update(cx, |_, _, cx| {
                            layout.update(cx, |layout, cx| {
                                if let Some(panel_id) = &panel_id {
                                    let (position, count) = (pointer, click_count);
                                    layout.start_dragging_edge_of_panel(
                                        panel_id, edge, position, count, cx,
                                    );
                                }
                            })
                        });
                        start.ok();
                    });
                    Ok(HostValue::Null)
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

/// The edge, and the press as `on_mouse_down` gives it: where it was in the window, and whether
/// it is the second of a double-click.
fn read_press_on_edge(
    arguments: &HostArguments,
) -> Result<(EdgeOfWindow, gpui::Point<gpui::Pixels>, usize), HostError> {
    let edge = match arguments.value(0)?.as_str() {
        Some("left") => EdgeOfWindow::Left,
        Some("right") => EdgeOfWindow::Right,
        Some("top") => EdgeOfWindow::Top,
        Some("bottom") => EdgeOfWindow::Bottom,
        _ => {
            return Err(HostError::new(
                "the edge is \"left\", \"right\", \"top\" or \"bottom\"",
            ));
        }
    };
    let press = arguments.value(1)?;
    let number = |value: Option<&HostValue>| value.and_then(HostValue::as_number);
    let position = press.get("position");
    let x = number(position.and_then(|position| position.get("x")));
    let y = number(position.and_then(|position| position.get("y")));
    let (Some(x), Some(y)) = (x, y) else {
        return Err(HostError::new(
            "pass the event that on_mouse_down gives, with its position",
        ));
    };
    let click_count = number(press.get("click_count")).unwrap_or(1.) as usize;
    Ok((edge, point(px(x as f32), px(y as f32)), click_count))
}

fn describe_position_of_panel(position: PositionOfPanel) -> HostValue {
    let describe_beside = |beside: Option<WhatIsBeside>| match beside {
        None => HostValue::Null,
        Some(WhatIsBeside::Pages) => "pages".into(),
        Some(WhatIsBeside::Panel(id)) => id.into(),
        Some(WhatIsBeside::Terminal) => "terminal".into(),
        Some(WhatIsBeside::Several) => "several".into(),
    };
    match position {
        PositionOfPanel::Docked {
            left,
            right,
            top,
            bottom,
            can_drag,
        } => HostObject::new()
            .field("type", "docked")
            .field("left", describe_beside(left))
            .field("right", describe_beside(right))
            .field("top", describe_beside(top))
            .field("bottom", describe_beside(bottom))
            .field("canDrag", describe_edges_that_can_be_dragged(can_drag))
            .into(),
        PositionOfPanel::Floating => HostObject::new().field("type", "floating").into(),
        PositionOfPanel::InTab => HostObject::new().field("type", "inTab").into(),
    }
}

fn describe_edges_that_can_be_dragged(can_drag: EdgesThatCanBeDragged) -> HostValue {
    HostObject::new()
        .field("left", can_drag.left)
        .field("right", can_drag.right)
        .field("top", can_drag.top)
        .field("bottom", can_drag.bottom)
        .into()
}
