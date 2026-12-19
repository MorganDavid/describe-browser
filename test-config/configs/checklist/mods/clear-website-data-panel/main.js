// Runs `browser.clearCookies` and `browser.clearSiteData` without asking first, and says
// when the browser is done, which can take a moment.

import { View, div } from "gpui-kit";
import { h_flex } from "gpui-base";
import { runAction } from "core/actions";
import { Button } from "core/ui";

export default class ClearWebsiteDataPanel extends View {
  init() {
    /** What the last press came to. */
    this.said = "";
  }

  render() {
    return h_flex().size_full().px(12).gap(8)
      .child(this.renderButton("Cookies", "browser.clearCookies"))
      .child(this.renderButton("Site data", "browser.clearSiteData"))
      .child(div().flex_1().truncate().child(this.said));
  }

  /** @param {"browser.clearCookies" | "browser.clearSiteData"} action */
  renderButton(what, action) {
    return Button.new(what).w(90).label(what).on_click((event, cx) => {
      this.said = `Clearing ${what.toLowerCase()}…`;
      cx.notify();
      cx.spawn(async (cx) => {
        try {
          await runAction(action);
          this.said = `${what} cleared`;
        } catch (error) {
          this.said = `Failed: ${error.message}`;
        }
        cx.notify();
      });
    });
  }
}
