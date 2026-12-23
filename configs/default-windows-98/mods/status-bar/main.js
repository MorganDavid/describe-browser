// The bar below the page: whether the page has loaded, and where it is from.

import { View, div } from "gpui-kit";
import { h_flex } from "gpui-base";
import { getShownTab } from "core/tabs";
import { Image } from "core/ui";
import { slightlySunken } from "./windows-98.js";

const WIDTH_OF_EMPTY_BOX = 24;
const WIDTH_OF_ZONE = 170;

export default class StatusBar extends View {
  render() {
    const tab = getShownTab();
    const isLoading = tab?.live === "loading";
    const isOnThisComputer = /^(mod|about|file):/.test(tab?.url ?? "about:");
    return h_flex().size_full().px(2).py(2).gap(2).text_size(11)
      .child(this.renderBox().flex_1().min_w_0()
        .child(Image.new("windows-98/icons/html-16.png").size(16))
        .child(div().flex_1().min_w_0().truncate().child(isLoading ? `Opening page ${tab.url}...` : "Done")))
      .children([1, 2, 3].map(() => this.renderBox().flex_none().w(WIDTH_OF_EMPTY_BOX)))
      .child(this.renderBox().flex_none().w(WIDTH_OF_ZONE)
        .child(Image.new(`windows-98/icons/${isOnThisComputer ? "my-computer" : "zone-internet"}-16.png`).size(16))
        .child(div().flex_1().min_w_0().truncate().child(isOnThisComputer ? "My Computer" : "Internet zone")));
  }

  renderBox() {
    return h_flex().h_full().px(4).gap(5).items_center().overflow_hidden().shadow(slightlySunken());
  }
}
