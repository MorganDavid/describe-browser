// The card of a glance, over the page area: `"position": "pages"` in `layout.json`. The page
// behind is dimmed, the glanced page is in a card 90% as wide, and beside it are buttons to
// close it or open it as a tab. A click on the dimmed part, or Escape, closes it. The data mod
// `glance` says which tab it shows, and opens and closes this panel.

import { View, div } from "gpui-kit";
import { h_flex, v_flex } from "gpui-base";
import { runAction } from "core/actions";
import { readFromDataMod } from "core/data";
import { closeFloatingPanel } from "core/panel";
import { getTheme } from "core/theme";
import { IconButton, TabPage } from "core/ui";

/** How much of the page behind still shows through the dimming, from 0 to 255, in hex. */
const SEE_THROUGH_DIMMING = "8c";

/** So that a press on the card or its buttons doesn't close it. */
const keepPress = (event, cx) => cx.stop_propagation();

export default class GlanceCard extends View {
  actions = {
    closeCard: () => closeFloatingPanel(),
  };

  render() {
    const glance = readFromDataMod("glance", "currentGlance").data ?? null;
    const theme = getTheme();
    const dimming = /** @type {import("gpui-kit").Color} */ (`${theme.foreground.slice(0, 7)}${SEE_THROUGH_DIMMING}`);
    // The page behind shows through the dimming.
    return h_flex().id("glance-dimming").size_full().p(16).gap(8).items_start().justify_center()
      .bg(dimming)
      .on_click(() => runAction("glance.closeGlance"))
      .on_key_down((event, cx) => {
        if (event.keystroke !== "escape") return;
        cx.stop_propagation();
        runAction("glance.closeGlance");
      })
      .when(glance !== null, (area) => area
        .child(div().id("glance-card").w("90%").h_full().rounded(12).overflow_hidden()
          .bg(theme.background).shadow_lg()
          .on_mouse_down("left", keepPress)
          .child(TabPage.new(glance.glanceTabId).size_full()))
        // On a solid background, or the page behind shows through the icons.
        .child(v_flex().flex_none().gap(4).p(4).rounded(10).bg(theme.background).shadow_md()
          .on_mouse_down("left", keepPress)
          .child(IconButton.new("close-glance", "x").tooltip("Close (Esc)")
            .on_click(() => runAction("glance.closeGlance")))
          .child(IconButton.new("expand-glance", "maximize-2").tooltip("Open as a tab")
            .on_click(() => runAction("glance.expandGlanceIntoTab")))));
  }
}
