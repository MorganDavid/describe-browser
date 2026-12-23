// Type a part of a name, and press Enter: an open tab, or something to do. Add your own to
// `findCommands`.

import { View, div } from "gpui-kit";
import { h_flex, Input, InputState, v_flex } from "gpui-base";
import { runDataModAction } from "core/data";
import { hidePanel, getPanels, showPanel } from "core/panels";
import { closeTab, getOpenTabs, getShownTab, goBackInTab, reloadTab, showTab } from "core/tabs";

const MOST_ROWS = 50;

export default class CommandPalette extends View {
  init() {
    this.chosen = 0;
    this.field = InputState.new({ placeholder: "Go to a tab, or do something" });
    this.field.on("change", (event, cx) => {
      this.chosen = 0;
      cx.notify();
    });
    this.field.on("submit", () => this.run(this.findMatches()[this.chosen]));
    this.field.on("blur", () => this.close());
  }

  render() {
    const matches = this.findMatches();
    return v_flex().size_full().bg("#ffffff")
      .on_key_down((event, cx) => this.handleKey(event.keystroke, cx))
      .child(div().flex_none().p(8)
        .child(Input.new(this.field).h(36).px(10)))
      .child(v_flex().id("matches").flex_1().min_h_0().overflow_y_scroll().px(8).pb(8)
        .when(matches.length === 0, (list) => list.child("Nothing has this name."))
        .children(matches.map((match, index) => this.renderMatch(match, index))));
  }

  renderMatch(match, index) {
    return h_flex().id(match.id).flex_none().gap(8).px(10).py(6).rounded(6)
      .when(index === this.chosen, (row) => row.bg("#dbeafe"))
      .hover((row) => row.bg("#e4e4e7"))
      .child(div().flex_1().min_w_0().truncate().child(match.name))
      .child(div().flex_none().text_color("#71717a").child(match.kind))
      // Before the field loses the keyboard, which closes this.
      .on_mouse_down("left", () => this.run(match));
  }

  handleKey(keystroke, cx) {
    if (keystroke === "escape") return this.close();
    const step = { down: 1, up: -1 }[keystroke];
    if (!step) return;
    const count = this.findMatches().length;
    this.chosen = Math.min(count - 1, Math.max(0, this.chosen + step));
    cx.notify();
  }

  findMatches() {
    const words = this.field.value().toLowerCase().split(/\s+/);
    const tabs = getOpenTabs().map((tab) => ({
      id: tab.id,
      name: tab.title || tab.url,
      kind: "Tab",
      run: () => showTab(tab.id),
    }));
    const all = [...this.findCommands(), ...tabs];
    const matches = all.filter(({ name }) =>
      words.every((word) => name.toLowerCase().includes(word)));
    return matches.slice(0, MOST_ROWS);
  }

  findCommands() {
    const tab = getShownTab();
    const tabList = getPanels().find(({ id }) => id === "vertical-tabs");
    const commands = [
      { name: "Open a new tab", run: () => runDataModAction("tab-opener", "openNewTab") },
      tab && { name: "Close this tab", run: () => closeTab(tab.id) },
      tab && { name: "Reload this page", run: () => reloadTab(tab.id) },
      tab && { name: "Go back", run: () => goBackInTab(tab.id) },
      tab && { name: "Find in this page", run: () => showPanel("page-search", { focus: true }) },
      tabList?.isShown
        && { name: "Hide the tab list", run: () => hidePanel("vertical-tabs") },
      tabList && !tabList.isShown
        && { name: "Show the tab list", run: () => showPanel("vertical-tabs") },
    ];
    return commands.filter(Boolean).map(({ name, run }) => ({ id: name, name, kind: "", run }));
  }

  run(match) {
    if (!match) return;
    this.close();
    match.run();
  }

  close() {
    this.field.set_value("");
    this.chosen = 0;
    hidePanel("command-palette");
  }
}
