// Has the same buttons as the address bar, from `core/component-library`, and a reload button
// that was copied from there and changed. A click on the round icon makes it turn.

import { View, div } from "gpui-kit";
import { h_flex } from "gpui-base";
import {
  renderBackAndForwardButtons,
  renderDownloadsButton,
  renderNewTabButton,
  renderReloadButton,
} from "core/component-library";
import { Icon } from "core/ui";
import { renderReloadButton as renderOwnReloadButton } from "./reload-button.js";

export default class ComponentLibraryPanel extends View {
  init() {
    this.isBusy = false;
  }

  render() {
    return h_flex().size_full().px(12).gap(8)
      .child(renderBackAndForwardButtons())
      .child(renderReloadButton())
      .child(renderNewTabButton())
      .child(renderDownloadsButton())
      .child(div().id("busy").on_click((event, cx) => {
        this.isBusy = !this.isBusy;
        cx.notify();
      }).child(Icon.new("loader-circle").rotates(this.isBusy)))
      .child(div().flex_1())
      .child(renderOwnReloadButton());
  }
}
