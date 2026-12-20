// Glance, like in Zen and Arc. Shift-click a link, or click one that the website made to open
// in a new tab (`target="_blank"`): its page opens in a tab of its own in the background, and
// the view mod `glance-card` draws that page in a card over the page you were on. That tab is
// in front, so Cmd+R, Cmd+W, Cmd+F and Cmd+L are about it. Closing the glance closes its tab.
// Opening it as a tab shows that tab, as if you had opened the link normally.
//
// The glance is the open tab with the `hiddenTabKind` "glance", and nothing else: this mod keeps
// nothing in memory, so it forgets nothing when it reloads. That tab has `isLeftOutOfTabLists`
// too, so `tab-organizer` leaves it out of every list. Both come with the tab, from the decision.
// Its `openerId` is the tab behind it.
//
// The first mod with an opinion about a link wins, in the order of their names. A mod that blocks
// links must be named before this one, or this one takes the clicks below first.
//
// Shift and not Alt: WebKit downloads a link that is Alt-clicked before any mod is asked.

import { runAction } from "core/actions";
import { closeTab, getOpenTabs, setHiddenTabKind, setTabIsLeftOutOfTabLists } from "core/tabs";

/** The `hiddenTabKind` of a glance's tab. */
const GLANCE_KIND = "glance";

/**
 * Shift-click on any link, or a plain click on one that would open a new tab. Cmd-click and
 * the middle button still open a tab in the background.
 * @param {{ modifiers: string[], mouseButton: string, defaultWhere: string }} press
 */
function isClickForGlance({ modifiers, mouseButton, defaultWhere }) {
  if (mouseButton !== "left") return false;
  const isShiftClick = modifiers.length === 1 && modifiers[0] === "shift";
  const isPlainClickForNewTab = modifiers.length === 0 && defaultWhere === "newTab";
  return isShiftClick || isPlainClickForNewTab;
}

/** The tab of the glance that is open, or `null`. */
function findGlanceTab() {
  return getOpenTabs().find((tab) => tab.hiddenTabKind === GLANCE_KIND) ?? null;
}

/** Closes the card, if it is open. Its tab is the caller's business. */
async function closeCard() {
  try {
    await runAction("glance-card.closeCard");
  } catch {
    // It was closed already, such as by Escape.
  }
}

/** Closes every glance's tab, and then the card, which shrinks empty. */
async function closeGlance() {
  // The tab first, so that the keyboard goes back to the page behind.
  for (const tab of getOpenTabs()) {
    if (tab.hiddenTabKind === GLANCE_KIND) closeTab(tab.id);
  }
  await closeCard();
}

/**
 * Makes the glance's tab an ordinary tab, which lists show below the tab behind it, while the card
 * grows into the page area. The card shows the tab when it has grown.
 * @returns {string | null} Its `id`, or `null` if there is no glance.
 */
function startExpandingGlanceIntoTab() {
  const tab = findGlanceTab();
  if (!tab) return null;
  // In the same turn, so that no list sees one without the other.
  setHiddenTabKind(tab.id, null);
  setTabIsLeftOutOfTabLists(tab.id, false);
  return tab.id;
}

/** @satisfies {import("core/data").DataMod} */
const dataMod = {
  actions: {
    closeGlance,
    startExpandingGlanceIntoTab,
  },
  decisions: {
    "link.onPressDecision"(press) {
      if (!isClickForGlance(press)) return;
      const from = getOpenTabs().find((tab) => tab.id === press.tabId);
      // A link in a glance opens in the same card.
      if (from?.hiddenTabKind === GLANCE_KIND) return { where: "here", url: press.url };
      return {
        where: "backgroundTab",
        url: press.url,
        newHiddenTabKind: GLANCE_KIND,
        newTabIsLeftOutOfTabLists: true,
      };
    },
  },
  events: {
    async "tab.onOpen"({ tab }) {
      if (tab.hiddenTabKind !== GLANCE_KIND) return;
      // One glance at a time: the newest. Two may open before either is heard of, such as with a
      // double-click, and then each hears of the other.
      const glances = getOpenTabs().filter((other) => other.hiddenTabKind === GLANCE_KIND);
      const newest = glances.reduce((newest, other) => other.openedAt > newest.openedAt ? other : newest, tab);
      if (newest.id !== tab.id) return;
      for (const other of glances) {
        if (other.id !== tab.id) closeTab(other.id);
      }
      await runAction("glance-card.openFloatingPanel");
      await runAction("glance-card.playOpening");
    },
    /** Another tab, such as from the list or Cmd+T: the glance was only for the tab behind it. */
    async "tab.onShow"({ tabId }) {
      const glance = findGlanceTab();
      if (!glance || tabId === glance.openerId) return;
      if (tabId !== glance.id) return await closeGlance();
      // Something showed the glance's tab itself: it is an ordinary tab now.
      startExpandingGlanceIntoTab();
      try {
        await runAction("glance-card.closeCardAtOnce");
      } catch {
        // It wasn't open.
      }
    },
    async "tab.onClose"({ tab }) {
      const glance = findGlanceTab();
      // Not if another glance took its place.
      if (tab.hiddenTabKind === GLANCE_KIND && !glance) await closeCard();
      else if (glance && tab.id === glance.openerId) await closeGlance();
    },
  },
};

export default dataMod;
