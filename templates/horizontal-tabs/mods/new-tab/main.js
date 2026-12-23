// The blank page of a new tab, at `mod://new-tab`. It is a mod and not `about:blank`, so that it has
// the colours of the theme, and a title.

import { View, div } from "gpui-kit";
import { runAction } from "core/actions";
import { getTheme } from "core/theme";

export default class NewTab extends View {
  /**
   * Runs once, when the tab is first on screen. Cmd+N gives the address the keyboard by itself, so
   * this is for a new tab that opened in another way, such as when the browser starts.
   */
  init(_props, cx) {
    cx.spawn(async () => {
      await runAction("horizontal-tabs.startTypingInNewTab");
    });
  }

  render() {
    return div().size_full().bg(getTheme().background);
  }
}
