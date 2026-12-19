import { div } from "gpui-kit";
import { getPanelPosition } from "core/panel";
import { isFullScreen } from "core/window";

/** How much of a row at the top macOS covers with its red, yellow and green buttons. */
const WIDTH_OF_WINDOW_BUTTONS = 80;

/**
 * An empty space as wide as the red, yellow and green buttons of macOS, if this panel is in the
 * top left corner of the window, where they are. Otherwise it is nothing: when a panel is at its
 * left or above it, or the window is in full screen, where macOS hides them. Put it first in the
 * row at the top of the panel, which should be about 44 pixels high, so that the buttons are in
 * its middle. Dragging it moves the window, as dragging around the buttons does in other apps.
 *
 * A narrow panel in the corner, such as a strip of icons 50 pixels wide, is in the corner too, so
 * it gets the space and is pushed wider. The panel beside it isn't, so it doesn't.
 */
export function renderEmptySpaceForWindowButtonsIfInCorner() {
  const position = getPanelPosition();
  const isInCorner = position?.type === "docked" && position.left === null &&
    position.top === null && !isFullScreen();
  return div().flex_none().h_full().w(isInCorner ? WIDTH_OF_WINDOW_BUTTONS : 0)
    .on_mouse_down("left", ({ click_count }) => {
      if (click_count === 2) window.zoom_window();
      else window.start_window_move();
    });
}
