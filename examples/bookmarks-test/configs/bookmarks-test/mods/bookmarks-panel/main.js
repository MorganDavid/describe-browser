// Shows every bookmark, and adds the page on screen. The data mod `bookmarks`
// keeps them, so every copy of this panel shows the same list.

import { View, div } from "gpui-kit";
import { v_flex } from "gpui-base";
import { runAction } from "core/actions";
import { readFromDataMod } from "core/data";
import { getShownTab, openTab } from "core/tabs";
import { getTheme } from "core/theme";
import { Button, IconButton, ListRow } from "core/ui";

export default class BookmarksPanel extends View {
  init() {
    this.problem = "";
  }

  render() {
    const tab = getShownTab();
    return v_flex().size_full().p(8).gap(8)
      .child(Button.new("add").icon("bookmark-plus").label("Bookmark this page").disabled(!tab)
        .on_click((event, cx) =>
          this.change(cx, () => runAction("bookmarks.add", { url: tab.url, title: tab.title || tab.url }))))
      .when(this.problem !== "", (panel) => panel.child(renderProblem(this.problem)))
      .child(v_flex().id("bookmarks").flex_1().min_h_0().overflow_y_scroll().gap(2)
        .children(this.renderBookmarks()));
  }

  renderBookmarks() {
    const { status, data, error } = readFromDataMod("bookmarks", "list");
    if (status === "missing") return [renderProblem("The bookmarks mod isn't installed.")];
    if (status === "loading") return [div().text_color(getTheme().muted_foreground).child("Loading …")];
    // After an error, `data` is still the last list that worked, if there was one.
    const problems = status === "error" ? [renderProblem(error)] : [];
    return [...problems, ...(data ?? []).map((bookmark) => this.renderBookmark(bookmark))];
  }

  renderBookmark({ id, url, title }) {
    return ListRow.new(id).icon("bookmark").label(title)
      .end_on_hover(IconButton.new(`remove-${id}`, "x").small().tooltip("Remove")
        .on_click((event, cx) => this.change(cx, () => runAction("bookmarks.remove", { id }))))
      .on_click(() => openTab(url));
  }

  change(cx, act) {
    cx.spawn(async (cx) => {
      let problem = "";
      try {
        await act();
      } catch (error) {
        problem = `Could not change the bookmarks: ${error.message}`;
      }
      if (problem === this.problem) return;
      this.problem = problem;
      cx.notify();
    });
  }
}

function renderProblem(text) {
  return div().text_color(getTheme().destructive).child(text);
}
