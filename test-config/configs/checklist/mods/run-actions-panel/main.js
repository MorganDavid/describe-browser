// Tries `runAction` of `core/actions`: with an action of its own panel, of another mod and
// of the browser, and with one that never stops running itself.

import { View } from "gpui-kit";
import { h_flex } from "gpui-base";
import { runAction } from "core/actions";
import { Button } from "core/ui";

export default class RunActionsPanel extends View {
  actions = {
    runAgain: () => runAction("run-actions-panel.runAgain"),
  };

  render() {
    return h_flex().size_full().px(12).gap(8)
      .child(this.renderButton("Hide this", () => runAction("run-actions-panel.hidePanel")))
      .child(this.renderButton("All mods", () => runAction("installed-mods-list.openFloatingPanel")))
      .child(this.renderButton("Zoom in", () => runAction("browser.zoomIn")))
      .child(this.renderButton("Loop", () => runAction("run-actions-panel.runAgain")));
  }

  renderButton(label, act) {
    return Button.new(label).w(90).label(label).on_click(act);
  }
}
