// The card of a glance, over the page area: `"position": "pages"` in `layout.json`. The page
// behind is dimmed, the glanced page is in a card 90% as wide, and beside it are buttons to
// close it or open it as a tab. A click on the dimmed part, or Escape, closes it. The data mod
// `glance` says which tab it shows, and opens and closes this panel through its actions.
//
// It moves calmly: it grows and fades in, shrinks and fades out, or grows into the tab. A web
// page can't fade or grow by itself, so the card is empty while it fades, and the page comes
// in once the card is still. While the card grows into a tab, the page grows with it.

import { View, div } from "gpui-kit";
import { v_flex } from "gpui-base";
import { runAction } from "core/actions";
import { readFromDataMod } from "core/data";
import { closeFloatingPanel } from "core/panel";
import { putTabInFront, setTabLabel, showTab } from "core/tabs";
import { getTheme } from "core/theme";
import { getCornerRadiusOfPages } from "core/window";
import { IconButton, TabPage } from "core/ui";

/** How much of the page behind still shows through the dimming, from 0 to 255. */
const DIMMING_AT_MOST = 0x8c;
/** How long each movement takes, in milliseconds. */
const OPENING_TAKES = 240;
const CLOSING_TAKES = 160;
const EXPANDING_TAKES = 240;
/** About one frame. The steps are counted, not timed, so that a slow frame doesn't skip. */
const ONE_STEP = 16;
/** Around the card, while it is open. */
const MARGIN = 16;
const CORNER_RADIUS = 12;

/** So that a press on the card or its buttons doesn't close it. */
const keepPress = (event, cx) => cx.stop_propagation();

/** Fast at first, then slow, as things settle. */
const easeOut = (progress) => 1 - (1 - progress) ** 3;

/** From `from` to `to`, `share` of the way. */
const between = (from, to, share) => from + (to - from) * share;

/**
 * What the card looks like at one moment.
 * @param {"opening" | "open" | "closing" | "expanding"} movement
 * @param {number} share How far it has moved, from 0 to 1, eased.
 * @param {number} cornerOfPages How round the page area is, which the tab will be.
 */
function lookAt(movement, share, cornerOfPages) {
  /** `shown` is 0 when it is gone, and 1 when it is open. */
  const small = (shown) => ({
    shown,
    widthPercent: between(80, 90, shown),
    heightPercent: between(92, 100, shown),
    margin: MARGIN,
    corner: CORNER_RADIUS,
    showsPage: false,
  });
  switch (movement) {
    case "opening":
      return small(share);
    case "closing":
      return small(1 - share);
    case "expanding":
      return {
        // The dimming and buttons fade, and the card fills the page area, page and all.
        shown: 1 - share,
        widthPercent: between(90, 100, share),
        heightPercent: 100,
        margin: between(MARGIN, 0, share),
        corner: between(CORNER_RADIUS, cornerOfPages, share),
        showsPage: true,
      };
    default:
      return { ...small(1), showsPage: true };
  }
}

export default class GlanceCard extends View {
  actions = {
    /** @param {{ tabId: string }} options */
    playOpening: ({ tabId }) => {
      this.tabId = tabId;
      this.move("opening", OPENING_TAKES, () => putTabInFront(tabId));
    },
    /** The glance's tab is closed already, or about to be. */
    closeCard: () => this.move("closing", CLOSING_TAKES, () => closeFloatingPanel()),
    /** For Cmd+L, which types into the tab at once. */
    closeCardAtOnce: () => {
      this.stopMoving();
      closeFloatingPanel();
    },
    playExpanding: () => {
      const tabId = this.tabId;
      this.move("expanding", EXPANDING_TAKES, async () => {
        if (tabId) {
          // An ordinary tab now, which lists of tabs show.
          setTabLabel(tabId, null);
          await showTab(tabId);
        }
        closeFloatingPanel();
      });
    },
  };

  init(props, cx) {
    /** Kept for the timer, because actions get no `cx`. */
    this.cx = cx;
    /** The glance's tab. Until `playOpening`, the one that the data mod has, such as after a reload. */
    this.tabId = null;
    /** @type {"opening" | "open" | "closing" | "expanding"} */
    this.movement = "open";
    this.progress = 1;
    this.ticking = null;
  }

  /**
   * Moves the card, and then calls `whenDone`.
   * @param {"opening" | "closing" | "expanding"} movement
   * @param {number} takes
   * @param {() => unknown} whenDone
   */
  move(movement, takes, whenDone) {
    this.stopMoving();
    this.movement = movement;
    this.progress = 0;
    this.cx.notify();
    this.ticking = this.cx.timer.every(ONE_STEP, (cx) => {
      this.progress = Math.min(1, this.progress + ONE_STEP / takes);
      cx.notify();
      if (this.progress < 1) return;
      this.stopMoving();
      if (movement === "opening") this.movement = "open";
      whenDone();
    });
  }

  stopMoving() {
    this.ticking?.cancel();
    this.ticking = null;
  }

  /** Only while it is open or opening, so that a second press doesn't undo a movement. */
  isSteady() {
    return this.movement === "open" || this.movement === "opening";
  }

  render() {
    const glance = readFromDataMod("glance", "currentGlance").data ?? null;
    const tabId = this.tabId ?? glance?.glanceTabId ?? null;
    const theme = getTheme();
    const cornerOfPages = getCornerRadiusOfPages();
    const look = lookAt(this.movement, easeOut(this.progress), cornerOfPages);
    const dimmingHex = Math.round(DIMMING_AT_MOST * look.shown).toString(16).padStart(2, "0");
    const dimming = /** @type {import("gpui-kit").Color} */ (`${theme.foreground.slice(0, 7)}${dimmingHex}`);
    const close = () => {
      if (this.isSteady()) runAction("glance.closeGlance");
    };
    // The page behind shows through the dimming, which has its corners, so that they stay round.
    return div().id("glance-dimming").flex().size_full().p(look.margin).items_center().justify_center()
      .bg(dimming).rounded(cornerOfPages)
      .on_click(close)
      .on_key_down((event, cx) => {
        if (event.keystroke !== "escape") return;
        cx.stop_propagation();
        close();
      })
      .when(tabId !== null, (area) => area
        .child(div().relative().w(`${look.widthPercent}%`).h(`${look.heightPercent}%`)
          .child(div().id("glance-card").size_full().rounded(look.corner).overflow_hidden()
            .bg(theme.background).opacity(this.movement === "expanding" ? 1 : look.shown)
            .when(look.shown > 0.5, (card) => card.shadow_lg())
            .on_mouse_down("left", keepPress)
            .when(look.showsPage, (card) => card.child(TabPage.new(tabId).size_full().rounded(look.corner))))
          // Beside the card, on a solid background, or the page behind shows through the icons.
          .child(v_flex().absolute().top(0).right(-48).gap(4).p(4).rounded(10)
            .bg(theme.background).shadow_md().opacity(look.shown)
            .on_mouse_down("left", keepPress)
            .child(IconButton.new("close-glance", "x").tooltip("Close (Esc)").on_click(close))
            .child(IconButton.new("expand-glance", "maximize-2").tooltip("Open as a tab")
              .on_click(() => {
                if (this.isSteady()) runAction("glance.expandGlanceIntoTab");
              })))));
  }
}
