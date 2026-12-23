// The blank page of a new tab, at `mod://new-tab`. It is a mod and not `about:blank`, so that it has
// the colours of the theme, and a title. It is also there when you close the last tab.

import { View, div } from "gpui-kit";
import { runAction } from "core/actions";
import { getTheme } from "core/theme";

export default class NewTab extends View {
  /**
   * Runs once, when the tab is first on screen. What you choose in the search box then opens in
   * this tab. Cmd+T opens the search box again.
   */
  init(_props, cx) {
    cx.spawn(async () => {
      await runAction("search-box.openFloatingPanel");
    });
  }

  render() {
    return div().size_full().bg(getTheme().background);
  }
}
