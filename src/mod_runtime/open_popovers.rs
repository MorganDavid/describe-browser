//! Notes that a mod has a popover open, such as a menu or a card that shows on hover. Neither
//! gpui-base nor gpui-shell tells. But a closed popover never draws its content, so the code
//! in `start_view_mod.js` puts the content of each in an element of ours, which notes that it
//! is drawn. The mod's author never sees this.

use super::CallingMod;
use gpui::{
    AnyElement, App, Bounds, Element, ElementId, Empty, GlobalElementId, InspectorElementId,
    IntoElement, LayoutId, Pixels, Window,
};
use gpui_shell::HostModule;
use std::{cell::Cell, panic::Location, rc::Rc};

/// Adds that element to what only the start code of this mod imports.
pub(super) fn add_note_of_open_popovers(
    module: HostModule,
    calling_mod: &CallingMod,
) -> HostModule {
    let has_open_popover = calling_mod.has_open_popover.clone();
    module.component("NotesThatItIsDrawn", move |mut given, _, _| {
        // Always one, and not in a box of its own, so that it is laid out as without this.
        let content = given.take_children().pop();
        NotesThatItIsDrawn {
            is_drawn: has_open_popover.clone(),
            content: content.unwrap_or_else(|| Empty.into_any_element()),
        }
        .into_any_element()
    })
}

struct NotesThatItIsDrawn {
    is_drawn: Rc<Cell<bool>>,
    content: AnyElement,
}

impl Element for NotesThatItIsDrawn {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        self.is_drawn.set(true);
        (self.content.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.content.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.content.paint(window, cx);
    }
}
