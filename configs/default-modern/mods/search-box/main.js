// A box over the page, for what you want to see next: an address, words to search for, a tab
// that is open already, or a page you visited. `tab-opener` decides what typed text means, and
// `history` remembers the pages. Up and Down choose a row, and Enter opens it.

import { View, div, svg } from "gpui-kit";
import { h_flex, v_flex } from "gpui-base";
import { runAction } from "core/actions";
import { readFromDataMod } from "core/data";
import { closeFloatingPanel } from "core/panel";
import { getOpenTabs, getShownTab, openTab, showTab } from "core/tabs";
import { getTheme } from "core/theme";
import { SiteIcon, TextField, TextFieldState } from "core/ui";

const WHAT_TO_TYPE = "Search or enter address…";
const MOST_ROWS = 6;
/** So that there is room for your history too. */
const MOST_TABS = 4;
const ROW_HEIGHT = 44;

/**
 * @typedef {object} Row
 * @property {"typed" | "tab" | "visit"} type
 * @property {string} id
 * @property {string} title
 * @property {string} url Nothing for typed text.
 */

export default class SearchBox extends View {
  init() {
    this.problem = "";
    /** @type {Row[]} What you see, from the last time it was drawn. */
    this.rows = [];
    /** The place of the chosen row. */
    this.chosen = 0;
    /** The last results, to show until the next ones are there. */
    this.latestVisits = [];
    this.latestKind = "search";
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
    const text = this.field.value().trim();
    this.rows = this.findRows(text);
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
    const website = row.type === "visit" ? nameWebsite(row.url) : "";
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
          ? svg(`icons/${this.latestKind === "address" ? "globe" : "search"}.svg`).size(16).text_color(quiet)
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
  describe({ type }) {
    if (type === "tab") return "Switch to Tab";
    if (type === "visit") return "Open";
    return this.latestKind === "address" ? "Open" : "Search";
  }

  /** @returns {Row[]} What you typed comes first, so that Enter opens just that. */
  findRows(text) {
    const typed = text === "" ? [] : [{ type: "typed", id: "text", title: text, url: "" }];
    if (text !== "") {
      this.latestKind = readFromDataMod("tab-opener", "kindOfTypedText", { text }).data ?? this.latestKind;
    }
    const tabs = this.findTabs(text);
    const visits = this.findVisits(text);
    return /** @type {Row[]} */ ([...typed, ...tabs, ...visits].slice(0, MOST_ROWS));
  }

  /** The last one you looked at comes first. Several with the same page are there once. */
  findTabs(text) {
    const words = text.toLowerCase().split(/\s+/).filter(Boolean);
    const shown = getShownTab();
    const seen = new Set(shown ? [shown.url] : []);
    return [...getOpenTabs()]
      .sort((one, other) => (other.lastViewedAt ?? 0) - (one.lastViewedAt ?? 0))
      .filter(({ id, title, url }) => {
        const all = `${title} ${url}`.toLowerCase();
        if (id === shown?.id || seen.has(url) || !words.every((word) => all.includes(word))) return false;
        seen.add(url);
        return true;
      })
      .slice(0, MOST_TABS)
      .map(({ id, title, url }) => ({ type: "tab", id, title: title || url, url }));
  }

  /** Pages that aren't open now. */
  findVisits(text) {
    const { data } = readFromDataMod("history", "visits", { search: text, limit: 100 });
    if (data) this.latestVisits = data;
    const seen = new Set(getOpenTabs().map(({ url }) => url));
    return this.latestVisits
      .filter(({ url }) => {
        if (seen.has(url)) return false;
        seen.add(url);
        return true;
      })
      .slice(0, MOST_ROWS)
      .map(({ id, title, url }) => ({ type: "visit", id, title: title || url, url }));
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
    if (text !== "" && this.chosen === 0) return this.openTypedText(text, cx);
    const row = this.rows[Math.min(this.chosen, this.rows.length - 1)];
    if (row) this.open(row, cx);
  }

  open(row, cx) {
    if (row.type === "typed") return this.openTypedText(row.title, cx);
    if (row.type === "tab") showTab(row.id);
    else openTab(row.url);
    closeFloatingPanel();
  }

  openTypedText(text, cx) {
    cx.spawn(async (cx) => {
      try {
        await runAction("tab-opener.openTypedText", { text });
        closeFloatingPanel();
      } catch (error) {
        this.problem = error.message;
        cx.notify();
      }
    });
  }
}

function nameWebsite(url) {
  return /^https?:\/\/(?:[^/@]*@)?(?:www\.)?([^/:?#]+)/.exec(url)?.[1] ?? "";
}
