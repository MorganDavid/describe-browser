// Shows pictures from `images/` in this config: a logo at two sizes, and a back button that is made
// of a small picture.

import { View, div } from "gpui-kit";
import { h_flex } from "gpui-base";
import { getShownTab, goBackInTab } from "core/tabs";
import { getTheme } from "core/theme";
import { Image } from "core/ui";

export default class ConfigImagesPanel extends View {
  render() {
    return h_flex().size_full().px(12).gap(12)
      .child(Image.new("four-squares.svg"))
      .child(Image.new("four-squares.svg").size(36))
      .child(this.renderBackButton());
  }

  renderBackButton() {
    const theme = getTheme();
    const tab = getShownTab();
    return div().id("back").flex_none().p(4).rounded(4)
      .when(!tab?.canGoBack, (button) => button.opacity(0.4))
      .when(Boolean(tab?.canGoBack), (button) => button
        .hover((style) => style.bg(theme.accent))
        .active((style) => style.bg(theme.border))
        .on_click(() => goBackInTab(tab.id)))
      .child(Image.new("buttons/back.png").size(32));
  }
}
