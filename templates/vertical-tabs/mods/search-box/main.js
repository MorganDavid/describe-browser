// A box over the page, for what you want to see next: an address, words to search for, a tab
// that is open already, or a page you visited. `SearchSuggestions` finds those and opens them, and
// this mod decides how they look. Up and Down choose a row, and Enter opens it.

import { View, div, svg } from "gpui-kit";
import { runAction } from "core/actions";
import { h_flex, v_flex } from "gpui-base";
import { SearchSuggestions } from "core/component-library";
import { closeFloatingPanel } from "core/panel";
import { getShownTab, navigateTab } from "core/tabs";
import { getTheme } from "core/theme";
import { SiteIcon, TextField, TextFieldState } from "core/ui";

const WHAT_TO_TYPE = "Search or enter address…";
const MOST_ROWS = 8;
/** Each has two rows. So that there is room for your history too. */
const MOST_TABS = 3;
const ROW_HEIGHT = 44;
/** The blank page of the mod `new-tab`. What you choose over it opens in its place. */
const NEW_TAB_URL = "mod://new-tab";

export default class SearchBox extends View {
  init() {
    this.problem = "";
    this.searchSuggestions = new SearchSuggestions({ mostRows: MOST_ROWS, mostTabs: MOST_TABS });
    /** What you see, from the last time it was drawn. */
    this.rows = [];
    /** The place of the chosen row. */
    this.chosen = 0;
    this.field = TextFieldState.new(WHAT_TO_TYPE);
    this.field.on("change", (event, cx) => {
      this.chosen = 0;
      this.problem = "";
      cx.notify();
    });
    this.field.on("submit", (event, cx) => this.openChosen(cx));
  }

  render() {
    const theme = getTheme();
    this.rows = this.searchSuggestions.findRows(this.field.value());
    const chosen = Math.min(this.chosen, this.rows.length - 1);
    return v_flex().id("search-box").w("46rem").rounded(16)
      .bg(theme.background).border_1().border_color(theme.border).shadow_xl()
      .on_key_down((event, cx) => this.moveWithKeys(event.keystroke, cx))
      .child(h_flex().flex_none().items_center().pl(20).pr(12).h(60).gap(8)
        .child(svg("icons/search.svg").flex_none().size(18).text_color(theme.muted_foreground))
        .child(TextField.new(this.field).plain().accessibility_label(WHAT_TO_TYPE)
          .flex_1().min_w_0().h(44).text_size(18)))
      .child(div().flex_none().h(1).bg(theme.border))
      // Always as high, or the field would jump while you type.
      .child(v_flex().flex_none().p(8).gap(2).h(MOST_ROWS * (ROW_HEIGHT + 2) + 14)
        .when(this.problem !== "", (list) => list.child(
          div().px(12).py(8).whitespace_normal().text_color(theme.destructive).child(this.problem)))
        .when(this.problem === "", (list) => list.children(
          this.rows.map((row, place) => this.renderRow(row, place, place === chosen)))));
  }

  renderRow(row, place, isChosen) {
    const theme = getTheme();
    const quiet = isChosen ? theme.primary_foreground : theme.muted_foreground;
    const website = row.type === "visit" ? row.website : "";
    return h_flex().id(`${row.type}-${row.id}`).flex_none().items_center().h(ROW_HEIGHT).px(10).gap(12)
      .rounded(10).cursor_pointer()
      .when(isChosen, (line) => line.bg(theme.primary).text_color(theme.primary_foreground))
      // Not `on_hover`, because a row that appears under a resting mouse isn't a choice.
      .on_mouse_move((event, cx) => {
        if (this.chosen === place) return;
        this.chosen = place;
        cx.notify();
      })
      .on_click((event, cx) => this.open(row, cx))
      .child(h_flex().flex_none().size(26).items_center().justify_center().rounded(7)
        .when(isChosen && row.type !== "typed", (tile) => tile.bg(theme.background))
        .child(row.type === "typed"
          ? svg(`icons/${row.kind === "address" ? "globe" : "search"}.svg`).size(16).text_color(quiet)
          : SiteIcon.new(row.url)))
      .child(div().min_w_0().truncate().text_size(14).font_medium().child(row.title))
      .when(website !== "" && website !== row.title, (line) => line.child(
        div().flex_none().max_w(200).truncate().text_size(13).text_color(quiet).child(`— ${website}`)))
      .child(div().flex_1())
      .when(row.type !== "visit" || isChosen, (line) => line.child(
        div().flex_none().text_size(13).text_color(quiet).child(this.describe(row))))
      .when(row.type !== "visit" || isChosen, (line) => line.child(
        h_flex().flex_none().size(24).items_center().justify_center().rounded(6)
          .bg(isChosen ? theme.background : theme.muted)
          .child(svg("icons/arrow-right.svg").size(14)
            .text_color(isChosen ? theme.primary : theme.muted_foreground))));
  }

  /** What Enter does with it. */
  describe({ type, kind }) {
    if (type === "tab") return "Switch to Tab";
    if (type === "page") return "Open in New Tab";
    if (type === "visit") return "Open";
    return kind === "address" ? "Open" : "Search";
  }

  /** After the last row comes the first. */
  moveWithKeys(keystroke, cx) {
    const step = { down: 1, up: -1 }[keystroke];
    if (!step || this.rows.length === 0) return;
    const chosen = Math.min(this.chosen, this.rows.length - 1);
    this.chosen = (chosen + step + this.rows.length) % this.rows.length;
    cx.notify();
  }

  openChosen(cx) {
    const text = this.field.value().trim();
    // Not from `rows`, which may be from before the last letter.
    if (text !== "" && this.chosen === 0) return this.closeAfter(() => this.openTypedText(text), cx);
    const row = this.rows[Math.min(this.chosen, this.rows.length - 1)];
    if (row) this.open(row, cx);
  }

  open(row, cx) {
    this.closeAfter(() => {
      if (row.type === "typed") return this.openTypedText(row.title);
      const blankTab = findShownNewTab();
      if (blankTab && row.type !== "tab") return void navigateTab(blankTab.id, row.url);
      return this.searchSuggestions.openRow(row);
    }, cx);
  }

  /** In the blank new tab on screen, or else in a new tab. */
  async openTypedText(text) {
    const blankTab = findShownNewTab();
    if (!blankTab) return this.searchSuggestions.openTypedText(text);
    await runAction("tab-opener.openTypedText", { text, tabId: blankTab.id });
  }

  /** Stays open if it fails, and says why. */
  closeAfter(openSomething, cx) {
    cx.spawn(async (cx) => {
      try {
        await openSomething();
        closeFloatingPanel();
      } catch (error) {
        this.problem = error.message;
        cx.notify();
      }
    });
  }
}

function findShownNewTab() {
  const tab = getShownTab();
  return tab?.url === NEW_TAB_URL ? tab : null;
}
