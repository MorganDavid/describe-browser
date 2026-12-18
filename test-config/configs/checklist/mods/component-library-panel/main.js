// Has the same buttons as the address bar, from `core/component-library`, and a reload button
// that was copied from there and changed. A click on the round icon makes it turn. The button with
// three dots opens a menu. The one after it copies the path of the setup folder.

import { View, div } from "gpui-kit";
import { h_flex } from "gpui-base";
import {
  ContextMenu,
  renderBackAndForwardButtons,
  renderCopyButton,
  renderDownloadsButton,
  renderNewTabButton,
  renderReloadButton,
} from "core/component-library";
import { getSetupFolderPath } from "core/setup-folder";
import { getShownTab, reloadTab } from "core/tabs";
import { Icon, IconButton } from "core/ui";
import { renderReloadButton as renderOwnReloadButton } from "./reload-button.js";

export default class ComponentLibraryPanel extends View {
  init() {
    this.isBusy = false;
    this.contextMenu = new ContextMenu();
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
      .child(this.contextMenu.renderBelow("more", IconButton.new("more", "ellipsis")
        .on_click((event, cx) => this.contextMenu.open("more", cx)), () => [
        { label: "Reload", onChoose: () => reloadTab(getShownTab().id) },
        { label: "Turn the icon", icon: "loader-circle", onChoose: () => { this.isBusy = !this.isBusy; } },
      ]))
      .child(renderCopyButton("copy-setup-folder", getSetupFolderPath()))
      .child(div().flex_1())
      .child(renderOwnReloadButton());
  }
}
