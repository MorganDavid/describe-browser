// Shows the steps of `hooks-checklist`: what to do, what should happen, and what did.
// Above them is which shortcuts come from a file.

import { View, div, svg } from "gpui-kit";
import { h_flex, v_flex } from "gpui-base";
import { Button } from "core/ui";
import { getTheme } from "core/theme";
import { readFromDataMod, runDataModAction } from "core/data";

const LOOKS = /** @type {const} */ ({
  untried: { icon: "circle", label: "Not tried", color: "muted_foreground" },
  worked: { icon: "circle-check", label: "Works", color: "primary" },
  wrong: { icon: "circle-x", label: "Not as expected", color: "destructive" },
});

export default class ChecklistPanel extends View {
  render() {
    const { data, error } = readFromDataMod("hooks-checklist", "steps");
    const steps = data ?? [];
    const worked = steps.filter(({ result }) => result?.worked).length;
    return v_flex().size_full()
      .child(v_flex().flex_none().p(12).gap(8)
        .child(div().font_bold().child(`${worked} of ${steps.length} work`))
        .child(h_flex().gap(8)
          .child(this.renderButton("Open test page", () => runDataModAction("hooks-checklist", "openTestPage")))
          .child(this.renderButton("Open two tabs", () => runDataModAction("hooks-checklist", "openTwoTabs")))
          .child(this.renderButton("Start again", () => runDataModAction("hooks-checklist", "startAgain")))))
      .when(Boolean(error), (panel) => panel.child(div().px(12).whitespace_normal().child(error ?? "")))
      .child(v_flex().id("steps").flex_1().min_h_0().overflow_y_scroll().px(12).pb(12).gap(8)
        .child(this.renderShortcuts())
        .children(steps.map((step, index) => this.renderStep(step, index + 1))));
  }

  renderShortcuts() {
    const { data } = readFromDataMod("hooks-checklist", "shortcuts");
    const theme = getTheme();
    return v_flex().id("shortcuts").flex_none().p(10).gap(4).rounded(6)
      .bg(theme.background).border_1().border_color(theme.border)
      .child(div().font_bold().child("Shortcuts that come from a file"))
      .children((data ?? []).map(({ from, shortcuts }) => v_flex().gap(4)
        .child(div().pt(4).text_color(theme.muted_foreground).child(`From ${from}`))
        .children(shortcuts.map(({ name, does }) => h_flex().items_start().gap(8)
          .child(div().w(112).flex_none().child(name))
          .child(div().flex_1().min_w_0().whitespace_normal().child(does))))))
      .child(div().pt(4).text_color(theme.muted_foreground).whitespace_normal()
        .child("Cmd+Q, Cmd+X, Cmd+C, Cmd+V and Cmd+A are fixed. No file can change them."));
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
