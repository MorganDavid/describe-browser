// One strip of the frame around the page. layout.json puts one on each side of the page, and
// gives the page a "cornerRadius", so that it looks like a card.
//
// The strip is in the theme's `behind_page_web_view`, the colour that also shows in the page's
// rounded corners, so the frame seems to go around them. Mods can't draw in those corners
// themselves: the page is a web view of macOS, which is over everything behind it.
//
// To remove the frame, take its four entries and "cornerRadius" out of layout.json.

import { View } from "gpui-kit";
import { renderPanelResizeHandle, renderWindowDragArea } from "core/component-library";
import { getTheme } from "core/theme";

const THICKNESS_OF_FRAME = 8;

export default class FrameAroundPage extends View {
  render() {
    // Along an edge on a line that can be dragged, such as the one beside the tabs, it resizes,
    // so that the edge of the page is where the line seems to be.
    const edges = /** @type {const} */ (["left", "right", "top", "bottom"]);
    const handles = edges.map((edge) => renderPanelResizeHandle({ edge, thickness: THICKNESS_OF_FRAME }));
    // All the rest moves the window, so that it can be held when the tabs are hidden.
    return renderWindowDragArea().relative().size_full().bg(getTheme().behind_page_web_view)
      .children(handles.filter(Boolean));
  }
}
