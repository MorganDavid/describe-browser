//! Draws something over the window, or over only one area of it, such as the pages.

use super::layout_file::EdgeOfWindow;
use gpui::{
    AnyElement, App, AvailableSpace, Bounds, Element, ElementId, GlobalElementId,
    InspectorElementId, LayoutId, Pixels, Position, Style, Window, point, px, relative, size,
};
use std::{cell::Cell, panic::Location, rc::Rc};

/// Where something is in the window, as it was last drawn. `None` if it wasn't.
pub(super) type AreaInWindow = Rc<Cell<Option<Bounds<Pixels>>>>;

/// Something along one edge of an area, such as a panel that slides in over the pages.
#[derive(Clone)]
pub(super) struct StripAtEdge {
    pub edge: EdgeOfWindow,
    /// How far it reaches into its area once all of it is there.
    pub length: Pixels,
    /// How much of that is there now, from 0 to 1.
    pub share_on_screen: f32,
    /// What it is at the edge of. Without an area, that is the whole window.
    pub area: AreaInWindow,
}

/// What is left of an area beside strips that each reach this far. One that isn't over the area
/// takes nothing off.
fn leave_out_strips(
    area: Bounds<Pixels>,
    strips: &[StripAtEdge],
    window: Bounds<Pixels>,
    find_reach: impl Fn(&StripAtEdge) -> Pixels,
) -> Bounds<Pixels> {
    let (mut left, mut right, mut top, mut bottom) =
        (area.left(), area.right(), area.top(), area.bottom());
    for strip in strips {
        let whole = strip.area.get().unwrap_or(window);
        let reach = find_reach(strip);
        let mut covered = whole;
        match strip.edge {
            EdgeOfWindow::Left => covered.size.width = reach,
            EdgeOfWindow::Right => {
                covered.origin.x = whole.right() - reach;
                covered.size.width = reach;
            }
            EdgeOfWindow::Top => covered.size.height = reach,
            EdgeOfWindow::Bottom => {
                covered.origin.y = whole.bottom() - reach;
                covered.size.height = reach;
            }
        }
        if !covered.intersects(&area) {
            continue;
        }
        match strip.edge {
            EdgeOfWindow::Left => left = left.max(covered.right()),
            EdgeOfWindow::Right => right = right.min(covered.left()),
            EdgeOfWindow::Top => top = top.max(covered.bottom()),
            EdgeOfWindow::Bottom => bottom = bottom.min(covered.top()),
        }
    }
    let size = size((right - left).max(px(0.)), (bottom - top).max(px(0.)));
    Bounds::new(point(left, top), size)
}

/// Gives `contents` exactly that area. Draw it after what is there, because only then is it
/// known where that is now. Without an area, it gets the whole window.
pub(super) struct PlacedOverArea {
    pub area: AreaInWindow,
    /// `contents` gets only what is left beside these, if it fits there. Otherwise it is over
    /// them.
    pub strips_to_stay_beside: Vec<StripAtEdge>,
    pub contents: AnyElement,
}

impl PlacedOverArea {
    /// Where `contents` goes now.
    fn find_place(
        &mut self,
        window_bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) -> Bounds<Pixels> {
        let area = self.area.get().unwrap_or(window_bounds);
        let strips = &self.strips_to_stay_beside;
        // Once every strip is all there, so that it doesn't jump in the middle of a slide.
        let in_the_end = leave_out_strips(area, strips, window_bounds, |strip| strip.length);
        if in_the_end == area {
            return area;
        }
        let as_large_as_it_wants = size(AvailableSpace::MaxContent, AvailableSpace::MaxContent);
        let wanted = self
            .contents
            .layout_as_root(as_large_as_it_wants, window, cx);
        // It is never larger than the whole area.
        let fits = wanted.width.min(area.size.width) <= in_the_end.size.width
            && wanted.height.min(area.size.height) <= in_the_end.size.height;
        match fits {
            true => leave_out_strips(area, strips, window_bounds, |strip| {
                strip.length * strip.share_on_screen
            }),
            false => area,
        }
    }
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
        let area = self.find_place(window_bounds, window, cx);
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
