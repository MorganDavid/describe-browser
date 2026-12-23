//! Draws something over the window, or over only one area of it, such as the pages.

use gpui::{
    AnyElement, App, AvailableSpace, Bounds, Element, ElementId, GlobalElementId,
    InspectorElementId, LayoutId, Pixels, Position, Style, Window, relative,
};
use std::{cell::Cell, panic::Location, rc::Rc};

/// Where something is in the window, as it was last drawn. `None` if it wasn't.
pub(super) type AreaInWindow = Rc<Cell<Option<Bounds<Pixels>>>>;

/// Gives `contents` exactly that area. Draw it after what is there, because only then is it
/// known where that is now. Without an area, it gets the whole window.
pub(super) struct PlacedOverArea {
    pub area: AreaInWindow,
    pub contents: AnyElement,
}

impl Element for PlacedOverArea {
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
        let mut style = Style {
            position: Position::Absolute,
            ..Style::default()
        };
        style.size.width = relative(1.).into();
        style.size.height = relative(1.).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window_bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let area = self.area.get().unwrap_or(window_bounds);
        let space = area.size.map(AvailableSpace::Definite);
        self.contents
            .prepaint_as_root(area.origin, space, window, cx);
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
        self.contents.paint(window, cx);
    }
}
