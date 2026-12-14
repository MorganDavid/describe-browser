// Has the same buttons as the address bar, from `core/component-library`, and a reload button
// that was copied from there and changed.

import { View, div } from "gpui-kit";
import { h_flex } from "gpui-base";
import {
  renderBackAndForwardButtons,
  renderDownloadsButton,
  renderNewTabButton,
  renderReloadButton,
} from "core/component-library";
import { renderReloadButton as renderOwnReloadButton } from "./reload-button.js";

export default class ComponentLibraryPanel extends View {
  render() {
    return h_flex().size_full().px(12).gap(8)
      .child(renderBackAndForwardButtons())
      .child(renderReloadButton())
      .child(renderNewTabButton())
      .child(renderDownloadsButton())
      .child(div().flex_1())
      .child(renderOwnReloadButton());
  }
}
