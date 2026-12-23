// Shows every bookmark, and adds the page on screen. The data mod `bookmarks`
// keeps them, so every copy of this panel shows the same list.

import { View, div } from "gpui-kit";
import { Button, h_flex, v_flex } from "gpui-base";
import { readFromDataMod, runDataModAction } from "core/data";
import { getShownTab, openTab } from "core/tabs";

export default class BookmarksPanel extends View {
  init() {
    this.problem = "";
  }

  render(cx) {
    const colors = cx.theme().colors;
    const tab = getShownTab();
    return v_flex().size_full().p(8).gap(8)
      .child(Button.new("add").flex_none().px(8).py(4).rounded(6).bg(colors.muted)
        .disabled(!tab)
        .child("Bookmark this page")
        .on_click((event, cx) =>
          this.change(cx, "add", { url: tab.url, title: tab.title || tab.url })))
      .when(this.problem !== "", (panel) => panel.child(this.problem))
      .child(v_flex().id("bookmarks").flex_1().min_h_0().overflow_y_scroll().gap(4)
        .children(this.renderBookmarks()));
  }

  renderBookmarks() {
    const { status, data, error } = readFromDataMod("bookmarks", "list");
    if (status === "missing") return [div().child("The bookmarks mod isn't installed.")];
    if (status === "loading") return [div().child("Loading …")];
    // After an error, `data` is still the last list that worked, if there was one.
    const problems = status === "error" ? [div().child(error)] : [];
    return [...problems, ...(data ?? []).map((bookmark) => this.renderBookmark(bookmark))];
  }

  renderBookmark({ id, url, title }) {
    return h_flex().id(id).flex_none().items_center().gap(4)
      .child(div().id(`open-${id}`).flex_1().min_w_0().truncate().px(8).py(4).rounded(6)
        .hover((row) => row.bg("#e4e4e7"))
        .child(title)
        .on_click(() => openTab(url)))
      .child(Button.new(`remove-${id}`).flex_none().size(24).tooltip("Remove")
        .child("×")
        .on_click((event, cx) => this.change(cx, "remove", { id })));
  }

  change(cx, action, options) {
    cx.spawn(async (cx) => {
      let problem = "";
      try {
        await runDataModAction("bookmarks", action, options);
      } catch (error) {
        problem = `Could not change the bookmarks: ${error.message}`;
      }
      if (problem === this.problem) return;
      this.problem = problem;
      cx.notify();
    });
  }
}
