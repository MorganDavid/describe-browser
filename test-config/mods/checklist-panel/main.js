// Shows the steps of `hooks-checklist`: what to do, what should happen, and what did.

import { View, div, svg } from "gpui-kit";
import { h_flex, v_flex } from "gpui-base";
import { Button, Switch } from "core/ui";
import { getTheme } from "core/theme";
import { readFromDataMod, runDataModAction } from "core/data";

const LOOKS = /** @type {const} */ ({
  untried: { icon: "circle", label: "Not tried", color: "muted_foreground" },
  worked: { icon: "circle-check", label: "Works", color: "primary" },
  wrong: { icon: "circle-x", label: "Not as expected", color: "destructive" },
});

export default class ChecklistPanel extends View {
  init() {
    this.hidesWhatWorks = false;
  }

  render() {
    const { data, error } = readFromDataMod("hooks-checklist", "steps");
    const steps = data ?? [];
    const worked = steps.filter(({ result }) => result?.worked).length;
    return v_flex().size_full()
      .child(v_flex().flex_none().p(12).gap(8)
        .child(h_flex().justify_between()
          .child(div().font_bold().child(`${worked} of ${steps.length} work`))
          .child(Switch.new("hide").label("Hide what works").checked(this.hidesWhatWorks)
            .on_change((isOn, cx) => {
              this.hidesWhatWorks = isOn;
              cx.notify();
            })))
        .child(h_flex().gap(8)
          .child(this.renderButton("Open test page", () => runDataModAction("hooks-checklist", "openTestPage")))
          .child(this.renderButton("Open two tabs", () => runDataModAction("hooks-checklist", "openTwoTabs")))
          .child(this.renderButton("Start again", () => runDataModAction("hooks-checklist", "startAgain")))))
      .when(Boolean(error), (panel) => panel.child(div().px(12).whitespace_normal().child(error ?? "")))
      .child(v_flex().id("steps").flex_1().min_h_0().overflow_y_scroll().px(12).pb(12).gap(8)
        .children(steps.flatMap((step, index) =>
          this.hidesWhatWorks && step.result?.worked ? [] : [this.renderStep(step, index + 1)])));
  }

  renderButton(label, onClick) {
    return Button.new(label).w(120).label(label).on_click(onClick);
  }

  /** @param {{ id: string, hook?: string, title?: string, todo: string, expected: string, result: any }} step */
  renderStep({ id, hook, title, todo, expected, result }, number) {
    const theme = getTheme();
    const look = LOOKS[result === null ? "untried" : result.worked ? "worked" : "wrong"];
    return v_flex().id(id).flex_none().p(10).gap(4).rounded(6)
      .bg(theme.background).border_1().border_color(theme.border)
      .child(h_flex().justify_between()
        .child(div().font_bold().child(`${number}. ${title ?? hook}`))
        .child(h_flex().gap(6).text_color(theme[look.color])
          .child(svg(`icons/${look.icon}.svg`).size(14))
          .child(look.label)))
      .child(this.renderLine("Do", todo))
      .child(this.renderLine("Expect", expected))
      .when(result !== null, (step) => step.child(this.renderLine("Got", result?.happened ?? "")))
      // Nothing tells a mod how the window looks, so a person has to say it.
      .when(!hook && result === null, (step) => step.child(h_flex()
        .child(Button.new(`${id} works`).label("It works")
          .on_click(() => runDataModAction("hooks-checklist", "tickStep", { id })))));
  }

  renderLine(label, text) {
    return h_flex().items_start().gap(8)
      .child(div().w(52).flex_none().text_color(getTheme().muted_foreground).child(label))
      .child(div().flex_1().min_w_0().whitespace_normal().child(text));
  }
}
