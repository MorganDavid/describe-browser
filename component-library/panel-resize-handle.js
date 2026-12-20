import { div } from "gpui-kit";
import { getPanelPosition, startDraggingEdgeOfPanel } from "core/panel";

/**
 * A strip along one edge of this panel, `thickness` pixels into it, that drags the line that
 * edge lies on, just as the line itself does: dragging resizes, and a double-click puts back
 * the sizes from `layout.json`. Put it last in a view that is `relative()`, so that it is over
 * the rest. `null` where that edge can't be dragged now: at the edge of the window, beside a
 * hidden panel, or where one side of the line isn't `resizable`. See `canDrag` of
 * `getPanelPosition()`.
 *
 * The edge needn't be the panel's own line. A panel in a row or column has the edge of the row
 * or column where it is at its start or end, so a strip of a frame around the page can be a
 * handle for the line beside the frame.
 *
 * @param {{ edge: "left" | "right" | "top" | "bottom", thickness: number }} options
 */
export function renderPanelResizeHandle({ edge, thickness }) {
  const position = getPanelPosition();
  if (position?.type !== "docked" || !position.canDrag[edge]) return null;
  const handle = div().absolute();
  const placed = {
    left: () => handle.top(0).left(0).h_full().w(thickness).cursor_col_resize(),
    right: () => handle.top(0).right(0).h_full().w(thickness).cursor_col_resize(),
    top: () => handle.top(0).left(0).w_full().h(thickness).cursor_row_resize(),
    bottom: () => handle.bottom(0).left(0).w_full().h(thickness).cursor_row_resize(),
  }[edge]();
  return placed.on_mouse_down("left", (event, cx) => {
    // Not also a press on what is under it, such as a window drag area.
    cx.stop_propagation();
    startDraggingEdgeOfPanel(edge, event);
  });
}
