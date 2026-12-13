//! `core/panels`: showing, hiding and resizing the areas of the window. Where they are is
//! up to `layout.json`.

use super::{Caller, read_options, read_switch};
use crate::layout::PanelFacts;
use gpui::px;
use gpui_shell::{HostError, HostModule, HostObject, HostValue};

const TYPES_FOR_CORE_PANELS: &str = r#"
  /** A copy of what the browser knows about one area of the window. */
  export interface Panel {
    /** Its `id` in `layout.json`, or else the name of its mod. */
    readonly id: string;
    readonly mod: string;
    readonly isShown: boolean;
    /** Pixels along its row or column. Missing if it shares the space that is left. */
    readonly size?: number;
    /** Whether it is drawn over the rest of the window. */
    readonly isFloating: boolean;
  }

  /** Every panel of `layout.json`, also hidden ones. Your view draws again when they change. */
  export function getPanels(): readonly Panel[];

  // These work in clicks, and in the actions and events of a data mod, but not while
  // drawing. They last until `layout.json` is saved or the browser quits. An `id` that isn't
  // in `layout.json` is listed as a problem.

  export function showPanel(id: string, options?: {
    /** `true` puts the cursor in the first text field of the panel. Default: `false`. */
    focus?: boolean,
  }): void;
  /** Its mod keeps running, with its state. If it had the keyboard, the page gets it. */
  export function hidePanel(id: string): void;
  /** Stays within `min` and `max` of `layout.json`. */
  export function resizePanel(id: string, size: number): void;
"#;

pub(super) fn make_core_panels(caller: &Caller) -> HostModule {
    HostModule::new("core/panels")
        .declarations(TYPES_FOR_CORE_PANELS)
        .function("getPanels", {
            let caller = caller.clone();
            move |_| {
                caller.read_facts(&caller.layout, |layout| {
                    let panels: Vec<_> = layout.read_panels().iter().map(plain_panel).collect();
                    panels.into()
                })
            }
        })
        .function("showPanel", {
            let caller = caller.clone();
            move |arguments| {
                let id = arguments.string(0)?.to_string();
                let [focus] = read_options("showPanel", arguments, 1, ["focus"])?;
                let gives_keyboard = read_switch("showPanel", "focus", focus)?.unwrap_or(false);
                caller.request_from("showPanel", &caller.layout, move |layout, _, _, cx| {
                    layout.show_panel(&id, gives_keyboard, cx)
                })
            }
        })
        .function("hidePanel", {
            let caller = caller.clone();
            move |arguments| {
                let id = arguments.string(0)?.to_string();
                caller.request_from("hidePanel", &caller.layout, move |layout, _, _, cx| {
                    layout.hide_panel(&id, cx)
                })
            }
        })
        .function("resizePanel", {
            let caller = caller.clone();
            move |arguments| {
                let id = arguments.string(0)?.to_string();
                let size = arguments.number(1)?;
                if !size.is_finite() || size < 0. {
                    return Err(HostError::new(format!(
                        "resizePanel() takes a number of pixels, 0 or more, but got {size}"
                    )));
                }
                caller.request_from("resizePanel", &caller.layout, move |layout, _, _, cx| {
                    layout.resize_panel(&id, px(size as f32), cx)
                })
            }
        })
}

fn plain_panel(panel: &PanelFacts) -> HostValue {
    let plain = HostObject::new()
        .field("id", panel.id.as_str())
        .field("mod", panel.mod_id.as_str())
        .field("isShown", panel.is_shown)
        .field("isFloating", panel.floating.is_some());
    match panel.size {
        Some(size) => plain.field("size", f64::from(f32::from(size))),
        None => plain,
    }
    .into()
}
