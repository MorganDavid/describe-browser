// Shows the steps of `hooks-checklist`: what to do, what should happen, and what did.

import { View, div } from "gpui-kit";
import { Button, h_flex, v_flex } from "gpui-base";
import { readFromDataMod, runDataModAction } from "core/data";

const LOOKS = /** @type {const} */ ({
  untried: { sign: "○", label: "Not tried", color: "#71717a", background: "#ffffff" },
  worked: { sign: "✓", label: "Works", color: "#15803d", background: "#f0fdf4" },
  wrong: { sign: "✗", label: "Not as expected", color: "#b91c1c", background: "#fef2f2" },
});

export default class ChecklistPanel extends View {
  render() {
    const { data, error } = readFromDataMod("hooks-checklist", "steps");
    const steps = data ?? [];
    const worked = steps.filter(({ result }) => result?.worked).length;
    return v_flex().size_full().bg("#fafafa").text_color("#18181b")
      .child(v_flex().flex_none().p(12).gap(8)
        .child(div().font_bold().child(`Hooks: ${worked} of ${steps.length} work`))
        .child(h_flex().gap(8)
          .child(this.renderButton("Open test page", () => runDataModAction("hooks-checklist", "openTestPage")))
          .child(this.renderButton("Open two tabs", () => runDataModAction("hooks-checklist", "openTwoTabs")))
          .child(this.renderButton("Start again", () => runDataModAction("hooks-checklist", "startAgain")))))
      .when(Boolean(error), (panel) => panel.child(div().px(12).whitespace_normal().child(error ?? "")))
      .child(v_flex().id("steps").flex_1().min_h_0().overflow_y_scroll().px(12).pb(12).gap(8)
        .children(steps.map((step, index) => this.renderStep(step, index + 1))));
  }

  renderButton(label, onClick) {
    return Button.new(label).w(120).h(28).rounded(6).bg("#e4e4e7").child(label).on_click(onClick);
  }

  renderStep({ id, hook, todo, expected, result }, number) {
    const look = LOOKS[result === null ? "untried" : result.worked ? "worked" : "wrong"];
    return v_flex().id(id).flex_none().p(10).gap(4).rounded(6)
      .bg(look.background).border_1().border_color("#e4e4e7")
      .child(h_flex().justify_between()
        .child(div().font_bold().child(`${number}. ${hook}`))
        .child(div().text_color(look.color).font_bold().child(`${look.sign} ${look.label}`)))
      .child(this.renderLine("Do", todo))
      .child(this.renderLine("Expect", expected))
      .when(result !== null, (step) => step.child(this.renderLine("Got", result?.happened ?? "")));
  }

  renderLine(label, text) {
    return h_flex().items_start().gap(8)
      .child(div().w(52).flex_none().text_color("#71717a").child(label))
      .child(div().flex_1().min_w_0().whitespace_normal().child(text));
  }
}
