// Is hidden at the bottom of the window, and slides in when the mouse is there. Has a button that
// opens a floating panel, which shows this mod too, and a card that shows on hover. It stays while
// either is open, without any code for that.

import { View, div } from "gpui-kit";
import { h_flex, HoverCard } from "gpui-base";
import { runAction } from "core/actions";
import { getTheme } from "core/theme";
import { Button } from "core/ui";

export default class EdgePanel extends View {
  render() {
    return h_flex().size_full().px(12).gap(8)
      .child(Button.new("open").w(120).label("Open a box")
        .on_click(() => runAction("edge-panel.openFloatingPanel")))
      .child(HoverCard.new("card").anchor("bottom_left")
        .trigger(div().w(120).text_center().child("Rest here"))
        .content(this.renderCard()));
  }

  renderCard() {
    const theme = getTheme();
    return div().w(240).h(120).p(12).rounded(8).bg(theme.background)
      .border_1().border_color(theme.border).shadow_lg()
      .child("Move the mouse onto this card.");
  }
}
