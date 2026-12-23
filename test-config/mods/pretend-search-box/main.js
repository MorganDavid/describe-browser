// One text field, to try a floating panel with. What you type opens in a new tab.

import { View, div } from "gpui-kit";
import { v_flex } from "gpui-base";
import { runDataModAction } from "core/data";
import { closeFloatingPanel } from "core/panel";
import { getTheme } from "core/theme";
import { TextField, TextFieldState } from "core/ui";

export default class PretendSearchBox extends View {
  init() {
    this.problem = "";
    this.field = TextFieldState.new("Search, or type an address");
    this.field.on("submit", (event, cx) => this.openTypedText(cx));
  }

  render() {
    return v_flex().p(12).gap(4)
      .child(TextField.new(this.field).accessibility_label("Search, or type an address"))
      .when(this.problem !== "", (box) => box.child(
        div().text_color(getTheme().destructive).child(this.problem)));
  }

  openTypedText(cx) {
    const text = this.field.value();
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
