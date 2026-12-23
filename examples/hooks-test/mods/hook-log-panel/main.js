// Shows what `hook-log` wrote down, the newest first.

import { View, div } from "gpui-kit";
import { Button, v_flex } from "gpui-base";
import { readFromDataMod, runDataModAction } from "core/data";

export default class HookLogPanel extends View {
  render() {
    const { data, error } = readFromDataMod("hook-log", "list");
    return v_flex().size_full().p(8).gap(8).bg("#fafafa")
      .child(Button.new("clear").flex_none().px(8).py(4).rounded(6).bg("#e4e4e7")
        .child("Clear")
        .on_click(() => runDataModAction("hook-log", "clear")))
      .when(Boolean(error), (panel) => panel.child(div().whitespace_normal().child(error ?? "")))
      .child(v_flex().id("lines").flex_1().min_h_0().overflow_y_scroll().gap(6)
        .children((data ?? []).map((line) => this.renderLine(line))));
  }

  renderLine({ id, at, name, details }) {
    return v_flex().id(id).flex_none().px(8).py(4).rounded(6).bg("#ffffff")
      .child(`${new Date(at).toTimeString().slice(0, 8)}  ${name}`)
      .child(div().text_color("#71717a").whitespace_normal().child(details));
  }
}
