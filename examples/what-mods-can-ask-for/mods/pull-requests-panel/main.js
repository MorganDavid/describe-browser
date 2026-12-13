// Shows what `github-pull-requests` keeps, beside the page.

import { View, div } from "gpui-kit";
import { Input, InputState, v_flex } from "gpui-base";
import { readFromDataMod, runDataModAction } from "core/data";
import { openTab } from "core/tabs";

export default class PullRequestsPanel extends View {
  init() {
    this.problem = "";
    this.field = InputState.new({ placeholder: "A name on GitHub" });
    this.field.on("submit", (event, cx) => this.choosePerson(cx));
  }

  render() {
    const { data, error } = readFromDataMod("github-pull-requests", "read");
    const problem = this.problem || error;
    return v_flex().size_full().p(8).gap(8)
      .child(Input.new(this.field).h(28).px(10).bg("#ffffff").border_1().border_color("#d4d4d8"))
      .when(Boolean(problem), (panel) => panel.child(
        div().text_color("#b91c1c").whitespace_normal().child(problem ?? "")))
      .when(Boolean(data?.person), (panel) => panel.child(`Open pull requests of ${data.person}`))
      .child(v_flex().id("list").flex_1().min_h_0().overflow_y_scroll().gap(4)
        .children((data?.pullRequests ?? []).map((pullRequest) =>
          v_flex().id(pullRequest.url).flex_none().px(8).py(4).rounded(6)
            .hover((row) => row.bg("#e4e4e7"))
            .child(div().truncate().child(pullRequest.title))
            .child(div().truncate().text_color("#71717a").child(pullRequest.repository))
            .on_click(() => openTab(pullRequest.url)))));
  }

  choosePerson(cx) {
    const person = this.field.value();
    cx.spawn(async (cx) => {
      try {
        await runDataModAction("github-pull-requests", "choosePerson", { person });
        this.problem = "";
      } catch (error) {
        this.problem = error.message;
      }
      cx.notify();
    });
  }
}
