// Glance, like in Zen and Arc. Shift-click a link: its page opens in a tab of its own in the
// background, and the view mod `glance-card` draws that page in a card over the page you were
// on. That tab is in front, so Cmd+R, Cmd+W and Cmd+F are about it. Closing the glance closes
// its tab. Opening it as a tab shows that tab, as if you had opened the link normally.
//
// Shift and not Alt: WebKit downloads a link that is Alt-clicked before any mod is asked.

import { runAction } from "core/actions";
import { closeTab, getOpenTabs, openTab, setTabLabel, showTab } from "core/tabs";

/**
 * The glance that is open, or `null`. Only in memory: after a restart its tab is an
 * ordinary tab.
 * @type {{ glanceTabId: string, openerTabId: string } | null}
 */
let openGlance = null;

/** The label of a glance's tab, which lists of tabs leave out. The card removes it when it grows into the tab. */
const GLANCE_LABEL = "glance";

/** @param {{ modifiers: string[], mouseButton: string }} press */
function isShiftClick({ modifiers, mouseButton }) {
  return mouseButton === "left" && modifiers.length === 1 && modifiers[0] === "shift";
}

/** Closes the card, if it is open. Its tab is the caller's business. */
async function closeCard() {
  try {
    await runAction("glance-card.closeCard");
  } catch {
    // It was closed already, such as by Escape.
  }
}

/** The card puts the tab in front once it has grown, and its page is in it. */
async function openGlanceAt(url, openerTabId) {
  // Also one that this mod forgot, such as when it reloaded.
  for (const tab of getOpenTabs()) {
    if (tab.label === GLANCE_LABEL) closeTab(tab.id);
  }
  // With its label from the start, so that a list of tabs never shows it.
  const glanceTabId = openTab(url, { show: false, openerId: openerTabId, label: GLANCE_LABEL });
  openGlance = { glanceTabId, openerTabId };
  await runAction("glance-card.openFloatingPanel");
  await runAction("glance-card.playOpening", { tabId: glanceTabId });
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
  if (!openGlance) return;
  openGlance = null;
  await runAction("glance-card.playExpanding");
}

/** Without moving, for Cmd+L, which types into the tab at once. */
async function expandGlanceIntoTabAtOnce() {
  if (!openGlance) return;
  const { glanceTabId } = openGlance;
  openGlance = null;
  setTabLabel(glanceTabId, null);
  await showTab(glanceTabId);
  await runAction("glance-card.closeCardAtOnce");
}

/** @satisfies {import("core/data").DataMod} */
const dataMod = {
  queries: {
    /** @returns {{ glanceTabId: string, openerTabId: string } | null} */
    currentGlance: () => openGlance,
  },
  actions: {
    closeGlance,
    expandGlanceIntoTab,
  },
  decisions: {
    "link.onPressDecision"(press) {
      if (isShiftClick(press)) return { where: "nowhere" };
    },
  },
  events: {
    async "link.onPress"(press) {
      if (press.where === "nowhere" && isShiftClick(press)) await openGlanceAt(press.url, press.tabId);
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
