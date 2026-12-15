import { div } from "gpui-kit";

/**
 * An empty area that fills the room left in a row. Dragging it moves the window, and a
 * double-click makes the window larger or smaller. There is no title bar, so put one in the
 * blank part of a row at the top of the window.
 *
 * Put nothing in it. Keep buttons, tabs and text fields beside it, or before it if they stop the
 * press with `cx.stop_propagation()` in `on_mouse_down`.
 */
export function renderWindowDragArea() {
  return div().flex_1().min_w_0().h_full()
    // Only a press here counts. `window_control_area("drag")` would also move the window when
    // something else is dragged over this, such as a tab or selected text.
    .on_mouse_down("left", ({ click_count }) => {
      if (click_count === 2) window.zoom_window();
      else window.start_window_move();
    });
}
