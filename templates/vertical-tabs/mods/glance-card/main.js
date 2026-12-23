// The card of a glance, over the page area: `"position": "fullPage"` in `layout.json`. The page
// behind is dimmed, the glanced page is in a card 90% as wide, and beside it are buttons to
// close it or open it as a tab. A click on the dimmed part, or Escape, closes it. The data mod
// `glance` opens and closes this panel through its actions.
//
// The glance is the open tab with the `hiddenTabKind` "glance", read from `getOpenTabs()` alone.
// This view changes nothing about tabs but which one is in front, and the one on screen once it
// has grown into it. Their kind and `isLeftOutOfTabLists` are the business of `glance`.
//
// The card is square, because a page drawn by a mod is: its cut corners would show the page
// beneath, not the card. The dimming has the corners of the page area, so that those stay round.
//
// It moves calmly. Opening, the dimming fades in and the empty card rises into place as it fades
// in. Its tab is open already, and loads meanwhile, at the width of the page area. Once the card
// is in place it draws the page. Closing, the card sinks and fades out. GPUI does these with
// `transition()`, without running this file at each frame. A web page can't fade or move by
// itself, so the card is empty then. Growing into the tab is in percentages, which `transition()`
// can't do, so a timer does that, and the page grows with the card.
//
// The page fades in once it has loaded: a cover in the card's colour is over it until then, and
// fades out. What is drawn after a page covers it, and it can be see-through.

import { View, div } from "gpui-kit";
import { v_flex } from "gpui-base";
import { runAction } from "core/actions";
import { closeFloatingPanel } from "core/panel";
import { getOpenTabs, getTabInFront, putTabInFront, showTab } from "core/tabs";
import { getTheme } from "core/theme";
import { getCornerRadiusOfPages } from "core/window";
import { IconButton, TabPage } from "core/ui";

/** The `hiddenTabKind` of a glance's tab, which `glance` gives it. */
const GLANCE_KIND = "glance";
/** How much of the page behind still shows through the dimming, from 0 to 255, in hex. */
const DIMMING = "8c";
/** How long each movement takes, in milliseconds. */
const OPENING_TAKES = 240;
const CLOSING_TAKES = 160;
const EXPANDING_TAKES = 240;
/** How far below its place the card is before it rises, and after it sinks, in pixels. */
const RISE = 24;
const SINK = 12;
/** How long the page takes to fade in once it has loaded, and how long it may take to load first. */
const PAGE_FADES_IN_FOR = 150;
const PAGE_MAY_LOAD_FOR = 1500;
/** Long enough for GPUI to draw the card once where it starts, so that it moves from there. */
const ONE_FRAME = 32;
/** One step of growing into the tab. The steps are counted, not timed, so a slow one doesn't skip. */
const ONE_STEP = 16;
/** Around the card, while it is open. */
const MARGIN = 16;

/** So that a press on the card or its buttons doesn't close it. */
const keepPress = (event, cx) => cx.stop_propagation();

/** Fast at first, then slow, as things settle. */
const easeOut = (progress) => 1 - (1 - progress) ** 3;

/** From `from` to `to`, `share` of the way. */
const between = (from, to, share) => from + (to - from) * share;

/** The `id` of the glance's tab, or `null`. */
const findGlanceTabId = () => getOpenTabs().find((tab) => tab.hiddenTabKind === GLANCE_KIND)?.id ?? null;

/**
 * Where the card is meant to be now. GPUI moves it there with `transition()`, except while it
 * grows into the tab, when `grown` says how far it is.
 * @param {"hidden" | "rising" | "open" | "closing" | "expanding"} movement
 * @param {number} grown From 0 to 1, eased.
 */
function lookAt(movement, grown) {
  switch (movement) {
    case "hidden":
      return { shown: 0, below: RISE, widthPercent: 90, margin: MARGIN, showsPage: false };
    case "rising":
      // Where it is going, empty: a page can't move with it.
      return { shown: 1, below: 0, widthPercent: 90, margin: MARGIN, showsPage: false };
    case "closing":
      return { shown: 0, below: SINK, widthPercent: 90, margin: MARGIN, showsPage: false };
    case "expanding":
      // The dimming and buttons go, and the card fills the page area, page and all.
      return {
        shown: 0,
        below: 0,
        widthPercent: between(90, 100, grown),
        margin: between(MARGIN, 0, grown),
        showsPage: true,
      };
    default:
      return { shown: 1, below: 0, widthPercent: 90, margin: MARGIN, showsPage: true };
  }
}

export default class GlanceCard extends View {
  actions = {
    /** The glance's tab is open already. */
    playOpening: () => {
      this.stopMoving();
      this.movement = "hidden";
      this.hasWaitedForPage = false;
      this.cx.notify();
      this.later(ONE_FRAME, () => {
        this.movement = "rising";
        this.later(OPENING_TAKES, () => {
          this.movement = "open";
          // With the frame that first draws the page in the card, so that its keys, such as
          // Escape, pass through the card from the start.
          const tabId = findGlanceTabId();
          if (tabId) putTabInFront(tabId);
          // A page that keeps loading, such as one with many ads, shows anyway.
          this.later(PAGE_MAY_LOAD_FOR, () => {
            this.hasWaitedForPage = true;
          });
        });
      });
    },
    /** The glance's tab is closed already, or about to be. */
    closeCard: () => {
      this.stopMoving();
      this.movement = "closing";
      this.cx.notify();
      this.later(CLOSING_TAKES, () => closeFloatingPanel());
    },
    /** When the glance's tab was shown by something else, and is on screen already. */
    closeCardAtOnce: () => {
      this.stopMoving();
      closeFloatingPanel();
    },
  };

  init(props, cx) {
    /** Kept for timers, because actions get no `cx`. */
    this.cx = cx;
    /**
     * Open at first only if the glance is in front already, such as after this file was saved
     * while a glance was open. Otherwise `playOpening` comes, and the card mustn't show the page
     * for a frame before it rises.
     * @type {"hidden" | "rising" | "open" | "closing" | "expanding"}
     */
    this.movement = getTabInFront()?.hiddenTabKind === GLANCE_KIND ? "open" : "hidden";
    this.grown = 0;
    /** Whether the page shows although it is still loading. */
    this.hasWaitedForPage = false;
    /** While it grows into the tab, which has no `hiddenTabKind` any more then. */
    this.expandingTabId = null;
    /** @type {import("gpui-kit").Task[]} */
    this.waiting = [];
    this.ticking = null;
    // Without a glance there is nothing to show, such as after this file was saved while the card
    // grew, or when the glance's tab closed before the card opened. An empty card would only be
    // in the way.
    if (!findGlanceTabId()) this.later(ONE_FRAME, () => closeFloatingPanel());
  }

  /**
   * Calls `then` after `milliseconds`, and draws again.
   * @param {number} milliseconds
   * @param {() => unknown} then
   */
  later(milliseconds, then) {
    this.waiting.push(this.cx.timer.after(milliseconds, (cx) => {
      then();
      cx.notify();
    }));
  }

  stopMoving() {
    for (const task of this.waiting) task.cancel();
    this.waiting = [];
    this.ticking?.cancel();
    this.ticking = null;
  }

  /** Not while it closes or grows, so that a second press doesn't undo that. */
  isSteady() {
    return this.movement === "open" || this.movement === "rising" || this.movement === "hidden";
  }

  /**
   * The card grows into the page area, and `glance` makes the tab an ordinary one meanwhile, which
   * lists show. Its `id` is kept first: without the kind, it isn't found by it.
   */
  async startExpanding() {
    const tabId = findGlanceTabId();
    if (!tabId) return;
    this.stopMoving();
    this.expandingTabId = tabId;
    this.movement = "expanding";
    this.grown = 0;
    this.cx.notify();
    this.ticking = this.cx.timer.every(ONE_STEP, (cx) => {
      this.grown = Math.min(1, this.grown + ONE_STEP / EXPANDING_TAKES);
      cx.notify();
      if (this.grown < 1) return;
      this.stopMoving();
      // In the same turn, so that no frame has the card open over a page area that shows the tab.
      showTab(tabId);
      closeFloatingPanel();
    });
    await runAction("glance.startExpandingGlanceIntoTab");
  }

  render() {
    const tabId = this.movement === "expanding" ? this.expandingTabId : findGlanceTabId();
    const theme = getTheme();
    const look = lookAt(this.movement, easeOut(this.grown));
    /** @type {import("gpui-shell").TransitionPolicy} */
    const motion = { duration: this.movement === "closing" ? CLOSING_TAKES : OPENING_TAKES, easing: "ease-out" };
    const tab = getOpenTabs().find(({ id }) => id === tabId);
    const isPageReady = tab?.live === "ready" || this.hasWaitedForPage || this.movement === "expanding";
    const dimming = /** @type {import("gpui-kit").Color} */ (`${theme.foreground.slice(0, 7)}${DIMMING}`);
    const close = () => {
      if (this.isSteady()) runAction("glance.closeGlance");
    };
    return div().id("glance-area").relative().flex().size_full().p(look.margin).items_center().justify_center()
      .on_click(close)
      .on_key_down((event, cx) => {
        if (event.keystroke !== "escape") return;
        cx.stop_propagation();
        close();
      })
      // The page behind shows through the dimming, which has its corners, so that they stay round.
      .child(div().id("glance-dimming").absolute().top(0).left(0).size_full()
        .rounded(getCornerRadiusOfPages()).bg(dimming)
        .opacity(look.shown).transition("opacity", motion))
      .child(div().id("glance-place").relative().w(`${look.widthPercent}%`).h_full()
        .top(look.below).transition("top", motion)
        .opacity(this.movement === "expanding" ? 1 : look.shown).transition("opacity", motion)
        .child(div().id("glance-card").relative().size_full().overflow_hidden().bg(theme.background).shadow_lg()
          .on_mouse_down("left", keepPress)
          .when(look.showsPage && tab !== undefined, (card) => card
            .child(TabPage.new(tabId).size_full())
            // After the page, so that it covers it, until the page has loaded.
            .child(div().id("glance-page-cover").absolute().top(0).left(0).size_full().bg(theme.background)
              .opacity(isPageReady ? 0 : 1).transition("opacity", { duration: PAGE_FADES_IN_FOR, easing: "ease-out" }))))
        // Beside the card, on a solid background, or the page behind shows through the icons.
        .when(this.movement !== "expanding", (place) => place
          .child(v_flex().absolute().top(0).right(-48).gap(4).p(4).rounded(10)
            .bg(theme.background).shadow_md()
            .on_mouse_down("left", keepPress)
            .child(IconButton.new("close-glance", "x").tooltip("Close (Esc)").on_click(close))
            .child(IconButton.new("expand-glance", "maximize-2").tooltip("Open as a tab")
              .on_click(() => {
                if (this.isSteady()) this.startExpanding();
              })))));
  }
}
