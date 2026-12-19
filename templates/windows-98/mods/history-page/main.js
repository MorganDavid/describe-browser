// The pages you visited, by day, in a tab at `mod://history-page`. The data mod `history`
// remembers them. The menu Tabs, Cmd+Y and typing `mod://history` (see `tab-opener`) open it.
// “Clear…” opens a menu: history, cookies or everything that websites keep. Each asks once more,
// and says what it does.

import { View, div, svg } from "gpui-kit";
import { h_flex, v_flex } from "gpui-base";
import { runAction } from "core/actions";
import { readFromDataMod } from "core/data";
import { openTab } from "core/tabs";
import { getTheme } from "core/theme";
import { ContextMenu } from "./context-menu.js";
import { sunken } from "./windows-98.js";
import { Button, IconButton, SiteIcon, TextField, TextFieldState } from "core/ui";

const DAYS = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
const MONTHS = ["January", "February", "March", "April", "May", "June", "July", "August",
  "September", "October", "November", "December"];
/** How many visits to show at first, and how many more each time you ask. */
const VISITS_AT_ONCE = 200;
/** What “Clear…” offers, and what it asks before it does it. */
const WHAT_CAN_BE_CLEARED = {
  history: {
    label: "Clear history", image: "toolbar-colour/history.png",
    question: "Forget all pages and closed tabs?", button: "Clear history",
  },
  cookies: {
    label: "Clear cookies", image: "toolbar-colour/delete.png",
    question: "Log out of every website?", button: "Clear cookies",
  },
  siteData: {
    label: "Clear all website data", image: "icons/zone-internet-16.png",
    question: "Log out everywhere, and remove what websites saved?", button: "Clear all",
  },
};
/** @typedef {keyof typeof WHAT_CAN_BE_CLEARED} NameOfWhatCanBeCleared */

/** @typedef {{ id: string, url: string, title: string, visitedAt: number }} Visit */

export default class HistoryPage extends View {
  init() {
    this.problem = "";
    /** What was cleared last, or is being cleared. */
    this.said = "";
    this.limit = VISITS_AT_ONCE;
    this.menu = new ContextMenu();
    /**
     * What it asks whether to clear, by its name in `WHAT_CAN_BE_CLEARED`, or `null`.
     * @type {NameOfWhatCanBeCleared | null}
     */
    this.isAskingAbout = null;
    /** The last result, to show until the next one is there. @type {Visit[]} */
    this.latest = [];
    this.search = TextFieldState.new("Search your history");
    this.search.on("change", (event, cx) => {
      this.limit = VISITS_AT_ONCE;
      cx.notify();
    });
  }

  render() {
    const theme = getTheme();
    const search = this.search.value().trim();
    const { status, data, error } = readFromDataMod("history", "visits", { search, limit: this.limit });
    if (data) this.latest = data;
    const visits = this.latest;
    const problem = this.problem || error
      || (status === "missing" ? "The mod “history” isn't installed, so nothing is remembered." : "");
    return v_flex().id("history").size_full().bg(theme.surface)
      .child(this.renderTop())
      .when(problem !== "", (page) => page.child(this.renderColumn(
        div().pb(12).whitespace_normal().text_color(theme.destructive).child(problem))))
      .when(problem === "" && this.said !== "", (page) => page.child(this.renderColumn(
        div().pb(12).whitespace_normal().text_color(theme.muted_foreground).child(this.said))))
      .child(v_flex().id("visits").flex_1().min_h_0().overflow_y_scroll()
        .child(this.renderColumn(v_flex().pb(40).gap(24)
          .children(groupByDay(visits).map((day) => this.renderDay(day)))
          .when(visits.length === 0 && status === "ready", (list) => list.child(this.renderEmpty(search)))
          .when(visits.length >= this.limit, (list) => list.child(h_flex().justify_center()
            .child(Button.new("more").label("Show older pages").on_click((event, cx) => {
              this.limit += VISITS_AT_ONCE;
              cx.notify();
            })))))));
  }

  /** Something in the middle of the window, that isn't too wide to read. */
  renderColumn(content) {
    return h_flex().flex_none().w_full().justify_center().px(24)
      .child(div().w_full().max_w(820).child(content));
  }

  renderTop() {
    return v_flex().flex_none()
      .child(this.renderColumn(v_flex().gap(16).pt(40).pb(20)
        .child(h_flex().items_center().h(36).gap(8)
          .child(div().flex_1().min_w_0().text_size(26).font_semibold().child("History"))
          .children(this.isAskingAbout ? this.renderQuestion(this.isAskingAbout) : [
            this.menu.renderBelow("clear", Button.new("clear").icon("trash").label("Clear…")
              .on_click((event, cx) => this.menu.open("clear", cx)), () => this.listWhatCanBeCleared(),
            // Its right edge below that of the button.
            { width: 240, left: -146 }),
          ]))
        .child(TextField.new(this.search).accessibility_label("Search your history").h(40))));
  }

  listWhatCanBeCleared() {
    const names = /** @type {NameOfWhatCanBeCleared[]} */ (Object.keys(WHAT_CAN_BE_CLEARED));
    return names.map((name) => ({
      label: WHAT_CAN_BE_CLEARED[name].label,
      image: WHAT_CAN_BE_CLEARED[name].image,
      onChoose: (cx) => {
        this.isAskingAbout = name;
        cx.notify();
      },
    }));
  }

  /** @param {NameOfWhatCanBeCleared} name */
  renderQuestion(name) {
    const { question, button } = WHAT_CAN_BE_CLEARED[name];
    return [
      div().flex_none().text_color(getTheme().muted_foreground).child(question),
      Button.new("keep").label("Cancel").on_click((event, cx) => {
        this.isAskingAbout = null;
        cx.notify();
      }),
      Button.new("clear-now").primary().label(button).on_click((event, cx) => {
        this.isAskingAbout = null;
        this.clear(name, cx);
      }),
    ];
  }

  /** @param {NameOfWhatCanBeCleared} name */
  clear(name, cx) {
    if (name === "history") {
      this.said = "";
      this.forget(cx, {});
    } else if (name === "cookies") {
      this.clearWebsiteData(cx, "browser.clearCookies", "cookies",
        "Cookies cleared. You are logged out of every website.");
    } else {
      this.clearWebsiteData(cx, "browser.clearSiteData", "website data",
        "Website data cleared: cookies, saved data and caches. You are logged out of every website.");
    }
  }

  renderEmpty(search) {
    const theme = getTheme();
    return v_flex().items_center().py(80).gap(12)
      .child(svg("icons/history.svg").size(28).text_color(theme.muted_foreground))
      .child(div().text_color(theme.muted_foreground)
        .child(search === "" ? "Pages that you visit appear here." : "No page matches your search."));
  }

  renderDay({ name, visits }) {
    const theme = getTheme();
    return v_flex().flex_none().gap(8)
      .child(div().px(4).text_size(13).font_semibold().text_color(theme.muted_foreground).child(name))
      .child(v_flex().p(4).bg(theme.background).shadow(sunken())
        .children(visits.map((visit) => this.renderVisit(visit))));
  }

  renderVisit({ id, url, title, visitedAt }) {
    const theme = getTheme();
    return h_flex().id(`row-${id}`).flex_none().items_center().pr(4)
      .hover((row) => row.bg(theme.accent))
      .child(h_flex().id(`open-${id}`).flex_1().min_w_0().items_center().px(10).py(8).gap(12)
        .cursor_pointer()
        .on_click(() => openTab(url))
        .child(div().flex_none().w(40).text_size(12).text_color(theme.muted_foreground)
          .child(describeTime(visitedAt)))
        .child(SiteIcon.new(url))
        .child(div().min_w_0().truncate().child(title || url))
        .child(div().flex_none().max_w(220).truncate().text_size(12).text_color(theme.muted_foreground)
          .child(nameWebsite(url))))
      .child(IconButton.new(`forget-${id}`, "x").small().tooltip("Forget this page")
        .on_click((event, cx) => this.forget(cx, { url })));
  }

  /** Every visit to one address, or everything. */
  forget(cx, what) {
    cx.spawn(async (cx) => {
      try {
        await runAction("history.forget", what);
        this.problem = "";
      } catch (error) {
        this.problem = `Could not change your history: ${error.message}`;
      }
      cx.notify();
    });
  }

  /**
   * Clearing can take a moment, so it says so until the browser is done.
   * @param {"browser.clearCookies" | "browser.clearSiteData"} action
   */
  clearWebsiteData(cx, action, what, done) {
    this.said = `Clearing ${what}…`;
    cx.notify();
    cx.spawn(async (cx) => {
      try {
        await runAction(action);
        this.problem = "";
        this.said = done;
      } catch (error) {
        this.said = "";
        this.problem = `Could not clear ${what}: ${error.message}`;
      }
      cx.notify();
    });
  }
}

/**
 * The same page is there once for each day, at its last visit.
 * @param {Visit[]} visits The last one first.
 */
function groupByDay(visits) {
  /** @type {{ name: string, visits: Visit[] }[]} */
  const days = [];
  let latestDay = "";
  let seen = new Set();
  for (const visit of visits) {
    const day = new Date(visit.visitedAt).toDateString();
    if (day !== latestDay) {
      latestDay = day;
      seen = new Set();
      days.push({ name: describeDay(visit.visitedAt), visits: [] });
    }
    if (seen.has(visit.url)) continue;
    seen.add(visit.url);
    days[days.length - 1].visits.push(visit);
  }
  return days;
}

function describeDay(time) {
  const then = new Date(time);
  const now = new Date();
  const yesterday = new Date(now.getFullYear(), now.getMonth(), now.getDate() - 1);
  const date = `${DAYS[then.getDay()]} ${then.getDate()} ${MONTHS[then.getMonth()]}`;
  if (then.toDateString() === now.toDateString()) return `Today, ${date}`;
  if (then.toDateString() === yesterday.toDateString()) return `Yesterday, ${date}`;
  return then.getFullYear() === now.getFullYear() ? date : `${date} ${then.getFullYear()}`;
}

function describeTime(time) {
  const then = new Date(time);
  return [then.getHours(), then.getMinutes()].map((part) => String(part).padStart(2, "0")).join(":");
}

function nameWebsite(url) {
  return /^https?:\/\/(?:[^/@]*@)?(?:www\.)?([^/:?#]+)/.exec(url)?.[1] ?? "";
}
