//! Draws something over the window, or over only the pages in it.

use gpui::{
    AnyElement, App, AvailableSpace, Bounds, Element, ElementId, GlobalElementId,
    InspectorElementId, LayoutId, Pixels, Position, Style, Window, relative,
};
use std::{cell::Cell, panic::Location, rc::Rc};

/// Where the pages are in the window, as they were last drawn. `None` without any.
pub(super) type AreaOfPages = Rc<Cell<Option<Bounds<Pixels>>>>;

/// Gives `contents` exactly the area of the pages. Draw it after them, because only then is
/// it known where they are now. Without an area, it gets the whole window.
pub(super) struct PlacedOverPages {
    pub area: AreaOfPages,
    pub contents: AnyElement,
}

impl Element for PlacedOverPages {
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
