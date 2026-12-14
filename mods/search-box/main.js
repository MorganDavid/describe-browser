// A box over the page, for what you want to see in a new tab: an address, or words to
// search for. `tab-opener` decides which of those it is, and has the search engine.

import { View, div } from "gpui-kit";
import { v_flex } from "gpui-base";
import { runDataModAction } from "core/data";
import { closeFloatingPanel } from "core/panel";
import { getTheme } from "core/theme";
import { TextField, TextFieldState } from "core/ui";

const WHAT_TO_TYPE = "Search, or type an address";

export default class SearchBox extends View {
  init() {
    this.problem = "";
    this.field = TextFieldState.new(WHAT_TO_TYPE);
    this.field.on("submit", (event, cx) => this.openTypedTextInNewTab(cx));
  }

  render() {
    const theme = getTheme();
    return v_flex().id("search-box").w("40rem").p(12).gap(4).rounded(14)
      .bg(theme.background).border_1().border_color(theme.border).shadow_xl()
      .child(TextField.new(this.field).accessibility_label(WHAT_TO_TYPE).h(44).text_size(18))
      .when(this.problem !== "", (box) => box.child(
        div().px(10).truncate().text_color(theme.destructive).child(this.problem)));
  }

  openTypedTextInNewTab(cx) {
    const text = this.field.value();
    if (text.trim() === "") return;
    cx.spawn(async (cx) => {
      try {
        await runDataModAction("tab-opener", "openTypedText", { text });
        closeFloatingPanel();
      } catch (error) {
        this.problem = error.message;
        cx.notify();
      }
    });
  }
}
