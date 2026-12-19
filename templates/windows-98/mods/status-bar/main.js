// The bar below the page: whether the page has loaded, and where it is from.

import { View, div } from "gpui-kit";
import { h_flex } from "gpui-base";
import { getShownTab } from "core/tabs";
import { getPanelPosition } from "core/panel";
import { getTheme } from "core/theme";
import { Image } from "core/ui";
import { slightlySunken } from "./windows-98.js";

const WIDTH_OF_EMPTY_BOX = 24;
const WIDTH_OF_ZONE = 170;

export default class StatusBar extends View {
  render() {
    const tab = getShownTab();
    const isLoading = tab?.live === "loading";
    const isOnThisComputer = /^(mod|about|file):/.test(tab?.url ?? "about:");
    return h_flex().relative().size_full().px(2).py(2).gap(2).text_size(11)
      .child(this.renderBox().flex_1().min_w_0()
        .child(Image.new("windows-98/icons/html-16.png").size(16))
        .child(div().flex_1().min_w_0().truncate().child(isLoading ? `Opening page ${tab.url}...` : "Done")))
      .children([1, 2, 3].map(() => this.renderBox().flex_none().w(WIDTH_OF_EMPTY_BOX)))
      .child(this.renderBox().flex_none().w(WIDTH_OF_ZONE)
        .child(Image.new(`windows-98/icons/${isOnThisComputer ? "my-computer" : "zone-internet"}-16.png`).size(16))
        .child(div().flex_1().min_w_0().truncate().child(isOnThisComputer ? "My Computer" : "Internet zone")))
      .children(renderLinesTowardWhatIsBeside());
  }

  renderBox() {
    return h_flex().h_full().px(4).gap(5).items_center().overflow_hidden().shadow(slightlySunken());
  }
}

/**
 * A line on each edge where something is beside this panel, such as the page, in the panel's own
 * outermost pixel, so that nothing in it moves. The browser draws no lines between panels: change
 * or remove these to change them. Dragging one still resizes the panel, if it can be resized.
 */
function renderLinesTowardWhatIsBeside() {
  const position = getPanelPosition();
  if (position?.type !== "docked") return [];
  const line = () => div().absolute().bg(getTheme().border);
  return [
    position.left && line().top(0).left(0).h_full().w(1),
    position.right && line().top(0).right(0).h_full().w(1),
    position.top && line().top(0).left(0).w_full().h(1),
    position.bottom && line().bottom(0).left(0).w_full().h(1),
  ].filter(Boolean);
}
