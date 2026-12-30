import { runAction } from "core/actions";
import { readFromDataMod } from "core/data";
import { getOpenTabs, getShownTab, openTab, showTab } from "core/tabs";

/**
 * @typedef {object} SuggestionRow
 * @property {"typed" | "tab" | "page" | "visit"} type What was typed, an open tab, the page of that tab
 *   to open once more, or a visited page. After each `tab` comes its `page`, for who doesn't want to switch.
 * @property {string} id For a visited page, its address.
 * @property {string} title
 * @property {string} url Empty for typed text.
 * @property {string} website Such as `example.com`. Empty for typed text, and without a website.
 * @property {"address" | "search"} [kind] Only for typed text: what opening it does.
 */

/**
 * Your mod's `mod.json` needs `"permissions": ["tabs:open-any-page"]`, for `openRow()`.
 *
 * What to suggest while someone types: the text itself, open tabs and visited pages. It draws
 * nothing, so each mod can show the rows in its own way, and decides which one is chosen.
 *
 * It remembers things, so make one in `init()` and keep it:
 * `this.searchSuggestions = new SearchSuggestions({ mostRows: 8, mostTabs: 3 })`. Call
 * `findRows(text)` in `render()`, and `openRow(row)` in a click.
 */
export class SearchSuggestions {
  /** @param {{ mostRows?: number, mostTabs?: number }} [options] Each tab takes two rows.
   *   Fewer tabs leave room for visited pages. */
  constructor({ mostRows = 8, mostTabs = 3 } = {}) {
    this.mostRows = mostRows;
    this.mostTabs = mostTabs;
    /** The last results, to show until those for the new text are there. */
    this.latestPages = [];
    /** @type {"address" | "search"} */
    this.latestKind = "search";
  }

  /**
   * Only while drawing. It never waits: your view draws again by itself when more is found.
   * Typed text comes first, so that Enter can open just that.
   * @param {string} text
   * @returns {SuggestionRow[]}
   */
  findRows(text) {
    const searched = text.trim();
    const typed = this.findTypedText(searched);
    // So that both rows of a tab fit.
    const mostTabs = Math.floor((this.mostRows - typed.length) / 2);
    const tabs = this.findOpenTabs(searched).slice(0, mostTabs)
      .flatMap((row) => [row, { ...row, type: /** @type {const} */ ("page") }]);
    return [...typed, ...tabs, ...this.findVisitedPages(searched)].slice(0, this.mostRows);
  }

  /** Not while drawing. Fails if typed text can't be opened. */
  async openRow({ type, id, title, url }) {
    if (type === "typed") await this.openTypedText(title);
    else if (type === "tab") showTab(id);
    else openTab(url);
  }

  /**
   * For Enter, because the rows may be from before the last letter. Fails if it can't be opened.
   * @param {string} text
   */
  async openTypedText(text) {
    await runAction("tab-opener.openTypedText", { text });
  }

  /** @returns {SuggestionRow[]} */
  findTypedText(text) {
    if (text === "") return [];
    const { data } = readFromDataMod("tab-opener", "kindOfTypedText", { text });
    this.latestKind = data ?? this.latestKind;
    return [{ type: "typed", id: "text", title: text, url: "", website: "", kind: this.latestKind }];
  }

  /**
   * The last one you looked at comes first. Several with the same page are there once. Tabs with
   * `isLeftOutOfTabLists`, such as a glance, aren't there.
   * @returns {SuggestionRow[]}
   */
  findOpenTabs(text) {
    const words = text.toLowerCase().split(/\s+/).filter(Boolean);
    const shown = getShownTab();
    const seen = new Set(shown ? [shown.url] : []);
    return [...getOpenTabs()]
      .sort((one, other) => (other.lastViewedAt ?? 0) - (one.lastViewedAt ?? 0))
      .filter(({ id, title, url, isLeftOutOfTabLists }) => {
        if (isLeftOutOfTabLists) return false;
        const all = `${title} ${url}`.toLowerCase();
        if (id === shown?.id || seen.has(url) || !words.every((word) => all.includes(word))) return false;
        seen.add(url);
        return true;
      })
      .slice(0, this.mostTabs)
      .map(({ id, title, url }) => describePage("tab", id, title, url));
  }

  /**
   * Pages that aren't open now. Those visited most, and most lately, come first.
   * @returns {SuggestionRow[]}
   */
  findVisitedPages(text) {
    const { data } = readFromDataMod("history", "pages", { search: text, limit: 100 });
    if (data) this.latestPages = data;
    const open = new Set(getOpenTabs().map(({ url }) => url));
    return this.latestPages
      .filter(({ url }) => !open.has(url))
      .slice(0, this.mostRows)
      .map(({ title, url }) => describePage("visit", url, title, url));
  }
}

/**
 * @param {"tab" | "visit"} type
 * @returns {SuggestionRow}
 */
function describePage(type, id, title, url) {
  const website = /^https?:\/\/(?:[^/@]*@)?(?:www\.)?([^/:?#]+)/.exec(url)?.[1] ?? "";
  return { type, id, title: title || url, url, website };
}
