// The list below the address while you type: what you typed, open tabs and pages you visited.
// `SearchSuggestions` finds them. The rows look like those in the search box of the template vertical-tabs.

import { div, svg } from "gpui-kit";
import { h_flex, Popup, v_flex } from "gpui-base";
import { SearchSuggestions } from "core/component-library";
import { getTheme } from "core/theme";
import { SiteIcon } from "core/ui";

const MOST_ROWS = 8;
/** Each has two rows. So that there is room for your history too. */
const MOST_TABS = 3;
const ROW_HEIGHT = 44;
/** From the tab to the list, which is then just below the bar. */
const PIXELS_BELOW_TAB = 8;

/** @typedef {ReturnType<SearchSuggestions["findRows"]>[number]} SuggestionRow */

/** Make one in `init()` and keep it, because it remembers which row is chosen. */
export class SuggestionsBelowAddress {
  /** @param {(row: SuggestionRow) => void} openRow For a click. */
  constructor(openRow) {
    this.openRow = openRow;
    this.searchSuggestions = new SearchSuggestions({ mostRows: MOST_ROWS, mostTabs: MOST_TABS });
    /** What you see, from the last time it was drawn. @type {SuggestionRow[]} */
    this.rows = [];
    this.chooseFirst();
  }

  chooseFirst() {
    /** The place of the chosen row. */
    this.chosen = 0;
  }

  /** @returns {SuggestionRow | undefined} */
  getChosenRow() {
    return this.rows[Math.min(this.chosen, this.rows.length - 1)];
  }

  /** After the last row comes the first. */
  moveWithKeys(keystroke, cx) {
    const step = { down: 1, up: -1 }[keystroke];
    if (!step || this.rows.length === 0) return;
    const chosen = Math.min(this.chosen, this.rows.length - 1);
    this.chosen = (chosen + step + this.rows.length) % this.rows.length;
    cx.notify();
  }

  /**
   * It hangs on something invisible below what it is in, which must be `.relative()`. It is a
   * `Popup` and not a `Popover`, because that would take the keyboard from the address.
   * @param {string} text
   * @param {boolean} isAddressOfTab Nothing was typed yet. Searching for that address would find nothing
   *   else, so the last tabs and pages are below it, as when there is no text.
   */
  render(text, isAddressOfTab) {
    this.rows = isAddressOfTab
      ? [...this.searchSuggestions.findTypedText(text.trim()), ...this.searchSuggestions.findRows("")]
        .slice(0, MOST_ROWS)
      : this.searchSuggestions.findRows(text);
    const chosen = Math.min(this.chosen, this.rows.length - 1);
    return div().absolute().bottom(-PIXELS_BELOW_TAB).left(0).child(
      Popup.new("suggestions", div().w(1).h(0)).anchor("top_left")
        .when(this.rows.length > 0, (popup) => popup.content(this.renderList(chosen))));
  }

  renderList(chosen) {
    const theme = getTheme();
    return v_flex().id("suggestions-list").w("46rem").p(8).gap(2).rounded(16)
      .bg(theme.background).border_1().border_color(theme.border).shadow_xl()
      // The tab would hear of it too, and be dragged.
      .on_mouse_down("left", (event, cx) => cx.stop_propagation())
      .children(this.rows.map((row, place) => this.renderRow(row, place, place === chosen)));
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
      .on_click(() => this.openRow(row))
      .child(h_flex().flex_none().size(26).items_center().justify_center().rounded(7)
        .when(isChosen && row.type !== "typed", (tile) => tile.bg(theme.background))
        .child(row.type === "typed"
          ? svg(`icons/${row.kind === "address" ? "globe" : "search"}.svg`).size(16).text_color(quiet)
          : SiteIcon.new(row.url)))
      .child(div().min_w_0().truncate().text_size(14).font_medium().child(row.title))
      .when(website !== "" && website !== row.title, (line) => line.child(
        div().flex_none().max_w(200).truncate().text_size(13).text_color(quiet).child(`— ${website}`)))
      .child(div().flex_1())
      .when(row.type !== "visit" || isChosen, (line) => line
        .child(div().flex_none().text_size(13).text_color(quiet).child(describeEnter(row)))
        .child(h_flex().flex_none().size(24).items_center().justify_center().rounded(6)
          .bg(isChosen ? theme.background : theme.muted)
          .child(svg("icons/arrow-right.svg").size(14)
            .text_color(isChosen ? theme.primary : theme.muted_foreground))));
  }
}

/** What Enter does with it. @param {SuggestionRow} row */
function describeEnter({ type, kind }) {
  if (type === "tab") return "Switch to Tab";
  if (type === "page") return "Open in This Tab";
  if (type === "visit") return "Open";
  return kind === "address" ? "Open" : "Search";
}
