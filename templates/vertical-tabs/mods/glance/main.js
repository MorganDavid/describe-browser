// Glance, like in Zen and Arc. Shift-click a link, or click one that the website made to open
// in a new tab (`target="_blank"`): its page opens in a tab of its own in the background, and
// the view mod `glance-card` draws that page in a card over the page you were on. That tab is
// in front, so Cmd+R, Cmd+W and Cmd+F are about it. Closing the glance closes its tab. Opening
// it as a tab shows that tab, as if you had opened the link normally.
//
// Shift and not Alt: WebKit downloads a link that is Alt-clicked before any mod is asked.

import { runAction } from "core/actions";
import { closeTab, getOpenTabs, openTab, setHiddenTabKind, showTab } from "core/tabs";

/**
 * The glance that is open, or `null`. Only in memory: after a restart its tab is an
 * ordinary tab.
 * `glanceTabId` is `null` until the card has risen, and asks for the page.
 * @type {{ url: string, glanceTabId: string | null, openerTabId: string } | null}
 */
let openGlance = null;

/** The hiddenTabKind of a glance's tab, which lists of tabs leave out. The card removes it when it grows into the tab. */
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

/** Closes the card, if it is open. Its tab is the caller's business. */
async function closeCard() {
  try {
    await runAction("glance-card.closeCard");
  } catch {
    // It was closed already, such as by Escape.
  }
}

/** The card rises first, empty, and then asks for the page with `openGlancedPage`. */
async function openGlanceAt(url, openerTabId) {
  // Also one that this mod forgot, such as when it reloaded.
  for (const tab of getOpenTabs()) {
    if (tab.hiddenTabKind === GLANCE_KIND) closeTab(tab.id);
  }
  openGlance = { url, glanceTabId: null, openerTabId };
  await runAction("glance-card.openFloatingPanel");
  await runAction("glance-card.playOpening");
}

/**
 * Opens the glanced page, now that the card is in place. A page chooses how it looks when it
 * loads, so it should load at the card's width, not at the page area's.
 * @returns {string | null} Its tab, or `null` if there is no glance.
 */
function openGlancedPage() {
  if (!openGlance) return null;
  if (openGlance.glanceTabId) return openGlance.glanceTabId;
  // With its hiddenTabKind from the start, so that a list of tabs never shows it.
  const glanceTabId = openTab(openGlance.url, {
    show: false,
    openerId: openGlance.openerTabId,
    hiddenTabKind: GLANCE_KIND,
    isLeftOutOfTabLists: true,
  });
  openGlance = { ...openGlance, glanceTabId };
  return glanceTabId;
}

/** Also closes the card when the glance was forgotten, such as after this mod reloaded. */
async function closeGlance() {
  const glanceTabId = openGlance?.glanceTabId;
  openGlance = null;
  // The tab first, so that the keyboard goes back to the page behind, and the card shrinks empty.
  if (glanceTabId) closeTab(glanceTabId);
  await closeCard();
}

/** The card grows into the page area, and then shows the tab and closes. */
async function expandGlanceIntoTab() {
  const tabId = openGlancedPage();
  if (!tabId) return;
  openGlance = null;
  await runAction("glance-card.playExpanding", { tabId });
}

/** Without moving, for Cmd+L, which types into the tab at once. */
async function expandGlanceIntoTabAtOnce() {
  const glanceTabId = openGlancedPage();
  if (!glanceTabId) return;
  openGlance = null;
  setHiddenTabKind(glanceTabId, null);
  await showTab(glanceTabId);
  await runAction("glance-card.closeCardAtOnce");
}

/** @satisfies {import("core/data").DataMod} */
const dataMod = {
  queries: {
    /** @returns {{ url: string, glanceTabId: string | null, openerTabId: string } | null} */
    currentGlance: () => openGlance,
  },
  actions: {
    /** @returns {string | null} The glance's tab. */
    openGlancedPage: () => openGlancedPage(),
    closeGlance,
    expandGlanceIntoTab,
    /** For Cmd+L: an address is typed into a tab, so a glance becomes one first. */
    async focusAddressField() {
      await expandGlanceIntoTabAtOnce();
      await runAction("vertical-tabs.focusAddressField");
    },
  },
  decisions: {
    "link.onPressDecision"(press) {
      if (isClickForGlance(press)) return { where: "nowhere" };
    },
  },
  events: {
    async "link.onPress"(press) {
      if (press.where === "nowhere" && isClickForGlance(press)) await openGlanceAt(press.url, press.tabId);
    },
    /** Another tab, such as from the list or Cmd+T: the glance was only for the tab behind it. */
    async "tab.onShow"({ tabId }) {
      if (!openGlance || tabId === openGlance.openerTabId) return;
      if (tabId === openGlance.glanceTabId) await expandGlanceIntoTabAtOnce();
      else await closeGlance();
    },
    async "tab.onClose"({ tab }) {
      if (!openGlance) return;
      if (tab.id === openGlance.glanceTabId) {
        openGlance = null;
        await closeCard();
      } else if (tab.id === openGlance.openerTabId) {
        await closeGlance();
      }
    },
  },
};

export default dataMod;
