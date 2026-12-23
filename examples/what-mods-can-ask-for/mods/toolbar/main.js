// Copies the address of the page, and shows and hides the other panels of this example.

import { View } from "gpui-kit";
import { Button, h_flex } from "gpui-base";
import { writeClipboard } from "core/clipboard";
import { getPanels, hidePanel, showPanel } from "core/panels";
import { getShownTab } from "core/tabs";

export default class Toolbar extends View {
  render() {
    const tab = getShownTab();
    return h_flex().size_full().items_center().gap(4).px(4).bg("#fafafa")
      .child(Button.new("copy").px(8).py(4).rounded(6).tooltip("Copy the address of this page")
        .disabled(!tab)
        .child("Copy")
        .on_click(() => writeClipboard(tab.url)))
      .child(this.renderToggle("vertical-tabs", "Tabs", false))
      .child(this.renderToggle("page-search", "Find", true))
      .child(this.renderToggle("history-panel", "History", true))
      .child(this.renderToggle("pull-requests-panel", "GitHub", false))
      .child(this.renderToggle("command-palette", "Go to", true));
  }

  renderToggle(panelId, label, focus) {
    const panel = getPanels().find(({ id }) => id === panelId);
    return Button.new(panelId).px(8).py(4).rounded(6)
      .disabled(!panel)
      .when(panel?.isShown, (button) => button.bg("#e4e4e7"))
      .child(label)
      .on_click(() => panel.isShown ? hidePanel(panelId) : showPanel(panelId, { focus }));
  }
}
