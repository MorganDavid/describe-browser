// The box of Cmd+F. It finds what you type in the page on screen, colours every match, and
// goes from one to the next. `core/page` does the work in the page.

import { View, div } from "gpui-kit";
import { h_flex, v_flex } from "gpui-base";
import { findInPage, highlightRanges, scrollToRange } from "core/page";
import { closeFloatingPanel } from "core/panel";
import { getShownTab } from "core/tabs";
import { getTheme } from "core/theme";
import { IconButton, TextField, TextFieldState } from "core/ui";
import { raised, renderRaisedButton, renderTitleBar, sunken } from "./windows-98.js";

const ALL_MATCHES = "all matches";
const CURRENT_MATCH = "the match you are on";
/** Only these are coloured. More are asked for if you go that far. */
const MOST_MATCHES = 1000;

/** How long to wait until you stop typing. Short words have the most matches. */
const millisecondsToWait = (text) => (text.length < 3 ? 200 : 80);

const isSameRange = (one, other) =>
  one.start === other.start && one.text === other.text && one.frame === other.frame;

/** Changes when the page that you see does, as far as a mod can know. */
const describePage = (tab) => (tab ? `${tab.id} ${tab.live} ${tab.url}` : "");

export default class FindInPage extends View {
  /** What others can ask for, such as `shortcuts.json`. */
  actions = {
    showNextMatch: () => this.moveBy(1),
    showPreviousMatch: () => this.moveBy(-1),
  };

  init() {
    this.latestSearch = 0;
    /** What is searched for now, or was the last time. */
    this.latestText = "";
    /** What the matches below are from. */
    this.searchedText = "";
    this.searchedTabId = null;
    this.searchedPage = describePage(getShownTab());
    /** @type {readonly import("core/page").TextMatch[]} */
    this.matches = [];
    /** May be more than there are `matches`. */
    this.count = 0;
    /** The place of the match that you are on. */
    this.current = 0;
    this.problem = "";
    this.field = TextFieldState.new("Find in page");
    this.field.on("change", (event, cx) => this.findWhenYouStopTyping(cx));
    this.field.on("submit", (event, cx) => {
      cx.spawn(async (cx) => {
        await this.moveBy(event.shift ? -1 : 1);
        cx.notify();
      });
    });
  }

  render(cx) {
    this.findAgainIfThePageIsAnother(cx);
    const theme = getTheme();
    const canMove = this.count > 0;
    return v_flex().id("find").w("24rem").p(3).gap(4)
      .bg(theme.surface).shadow(raised())
      .child(renderTitleBar("Find", () => closeFloatingPanel()))
      .child(h_flex().items_center().gap(3).p(5)
        .child(h_flex().flex_1().min_w_0().h(28).px(4).items_center().bg(theme.background).shadow(sunken())
          .child(TextField.new(this.field).plain().accessibility_label("Find in page")
            .flex_1().min_w_0().h(24)))
        .when(this.searchedText !== "", (row) => row.child(
          div().flex_none().px(6).text_color(theme.muted_foreground).child(this.describePlace())))
        .child(this.renderButton("previous", "chevron-up", "Previous match", canMove,
          () => this.moveBy(-1)))
        .child(this.renderButton("next", "chevron-down", "Next match", canMove,
          () => this.moveBy(1))))
      .when(this.problem !== "", (box) => box.child(
        div().px(10).pb(4).whitespace_normal().text_color(theme.destructive).child(this.problem)));
  }

  renderButton(id, icon, tooltip, isUsable, act) {
    return renderRaisedButton(id, IconButton.new(id, icon).small().tooltip(tooltip).disabled(!isUsable)
      .on_click((event, cx) => {
        cx.spawn(async (cx) => {
          await act();
          cx.notify();
        });
      }));
  }

  describePlace() {
    return this.count === 0 ? "0/0" : `${this.current + 1}/${this.count}`;
  }

  findWhenYouStopTyping(cx) {
    // Enter also sends a `change`, and has already searched.
    if (this.field.value() === this.latestText) return;
    const thisSearch = ++this.latestSearch;
    cx.spawn(async (cx) => {
      const text = this.field.value();
      // An empty field removes the colours at once.
      if (text !== "") await cx.sleep(millisecondsToWait(text));
      if (thisSearch !== this.latestSearch) return; // You typed on.
      await this.find();
      cx.notify();
    });
  }

  /** You may have loaded another page, or shown another tab. Drawing can't search itself. */
  findAgainIfThePageIsAnother(cx) {
    const page = describePage(getShownTab());
    if (page === this.searchedPage) return;
    this.searchedPage = page;
    cx.spawn(async (cx) => {
      await cx.sleep(0);
      if (this.field.value() === "") return;
      // You didn't ask for it now, so the page stays where it is.
      await this.find({ scrolls: false });
      cx.notify();
    });
  }

  /** After the last match comes the first. */
  async moveBy(step) {
    if (this.field.value() !== this.searchedText || this.count === 0) return this.find();
    this.current = (this.current + step + this.count) % this.count;
    this.showCurrentMatch();
    // The page may have changed since the last search.
    await this.find({ keepsPlace: true });
  }

  async find({ keepsPlace = false, scrolls = true } = {}) {
    const thisSearch = ++this.latestSearch;
    const tab = getShownTab();
    const text = this.field.value();
    this.latestText = text;
    const previous = keepsPlace ? this.matches[this.current]?.range : undefined;
    /** @type {Awaited<ReturnType<typeof findInPage>>} */
    let found = { count: 0, matches: [] };
    let problem = "";
    if (tab && text !== "") {
      const limit = keepsPlace ? Math.max(MOST_MATCHES, this.current + 1) : MOST_MATCHES;
      try {
        found = await findInPage({ tabId: tab.id, text, limit });
      } catch (error) {
        problem = error.message;
      }
    }
    if (thisSearch !== this.latestSearch) return;

    if (this.searchedTabId !== null && this.searchedTabId !== tab?.id) {
      this.color(this.searchedTabId, ALL_MATCHES, [], "highlight");
      this.color(this.searchedTabId, CURRENT_MATCH, [], "highlight_strong");
    }
    this.searchedTabId = tab?.id ?? null;
    this.searchedText = text;
    this.matches = found.matches;
    this.count = found.count;
    this.problem = problem;
    const place = previous ? this.matches.findIndex(({ range }) => isSameRange(range, previous)) : -1;
    if (place >= 0) this.current = place;
    else this.current = keepsPlace ? Math.min(this.current, Math.max(0, this.count - 1)) : 0;
    if (!tab) return;
    this.color(tab.id, ALL_MATCHES, this.matches.map(({ range }) => range), "highlight");
    // If it is where it was, you are already there.
    this.showCurrentMatch({ scrolls: scrolls && place < 0 });
  }

  showCurrentMatch({ scrolls = true } = {}) {
    if (this.searchedTabId === null) return;
    const range = this.matches[this.current]?.range;
    this.color(this.searchedTabId, CURRENT_MATCH, range ? [range] : [], "highlight_strong");
    if (range && scrolls) scrollToRange({ tabId: this.searchedTabId, range });
  }

  /** @param {"highlight" | "highlight_strong"} themeColor */
  color(tabId, highlightName, ranges, themeColor) {
    highlightRanges({ tabId, highlightName, ranges, themeColor });
  }
}
