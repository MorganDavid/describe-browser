// Shows what `hook-log` wrote down, the newest first.

import { View, div } from "gpui-kit";
import { h_flex, v_flex } from "gpui-base";
import { Button } from "core/ui";
import { getTheme } from "core/theme";
import { runAction } from "core/actions";
import { readFromDataMod } from "core/data";

export default class HookLogPanel extends View {
  render() {
    const { data, error } = readFromDataMod("hook-log", "list");
    return v_flex().size_full().p(8).gap(8)
      .child(h_flex().flex_none().child(Button.new("clear").label("Clear")
        .on_click(() => runAction("hook-log.clear"))))
      .when(Boolean(error), (panel) => panel.child(div().whitespace_normal().child(error ?? "")))
      .child(v_flex().id("lines").flex_1().min_h_0().overflow_y_scroll().gap(6)
        .children((data ?? []).map((line) => this.renderLine(line))));
  }

  renderLine({ id, at, name, details }) {
    const theme = getTheme();
    return v_flex().id(id).flex_none().px(8).py(4).rounded(6).bg(theme.background)
      .child(`${new Date(at).toTimeString().slice(0, 8)}  ${name}`)
      .child(div().text_color(theme.muted_foreground).whitespace_normal().child(details));
  }
}
