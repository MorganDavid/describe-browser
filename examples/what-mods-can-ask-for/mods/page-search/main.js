// Finds text in the page on screen, and makes the page larger or smaller. It is hidden
// until the toolbar, or something else, shows its panel.

import { View, div } from "gpui-kit";
import { Button, h_flex, Input, InputState } from "gpui-base";
import { findInPage, setPageZoom } from "core/page";
import { hidePanel } from "core/panels";
import { getShownTab } from "core/tabs";

export default class PageSearch extends View {
  init() {
    this.answer = "";
    this.field = InputState.new({ placeholder: "Find in this page" });
    this.field.on("submit", (event, cx) => this.find(cx, false));
  }

  render() {
    const tab = getShownTab();
    return h_flex().size_full().items_center().px(8).gap(4).bg("#fafafa")
      .child(div().id("text").w(260)
        .on_key_down((event) => {
          if (event.keystroke === "escape") hidePanel("page-search");
        })
        .child(Input.new(this.field).h(28).px(10).rounded(6)
          .bg("#ffffff").border_1().border_color("#d4d4d8")))
      .child(this.renderButton("previous", "‹", "Previous", tab, (cx) => this.find(cx, true)))
      .child(this.renderButton("next", "›", "Next", tab, (cx) => this.find(cx, false)))
      .child(div().flex_1().min_w_0().truncate().child(this.answer))
      .child(this.renderButton("smaller", "−", "Smaller", tab, () => this.zoom(1 / 1.2)))
      .child(div().child(`${Math.round((tab?.zoom ?? 1) * 100)}%`))
      .child(this.renderButton("larger", "+", "Larger", tab, () => this.zoom(1.2)))
      .child(this.renderButton("close", "×", "Close", true, () => hidePanel("page-search")));
  }

  renderButton(id, label, tooltip, isUsable, act) {
    return Button.new(id).flex_none().size(28).rounded(6).tooltip(tooltip)
      .disabled(!isUsable)
      .child(label)
      .on_click((event, cx) => act(cx));
  }

  find(cx, backwards) {
    const tab = getShownTab();
    const text = this.field.value();
    if (!tab || text === "") return;
    const found = findInPage(tab.id, text, { backwards });
    cx.spawn(async (cx) => {
      this.answer = await found ? "" : `“${text}” isn't in this page.`;
      cx.notify();
    });
  }

  zoom(factor) {
    const { id, zoom } = getShownTab();
    // So that going back ends at exactly 1.
    const next = Math.round(zoom * factor * 100) / 100;
    setPageZoom(id, Math.min(5, Math.max(0.25, Math.abs(next - 1) < 0.05 ? 1 : next)));
  }
}
