// Glance, like in Zen and Arc. Shift-click a link: its page opens in a tab of its own in the
// background, and the view mod `glance-card` draws that page in a card over the page you were
// on. That tab is in front, so Cmd+R, Cmd+W and Cmd+F are about it. Closing the glance closes
// its tab. Opening it as a tab shows that tab, as if you had opened the link normally.
//
// Shift and not Alt: WebKit downloads a link that is Alt-clicked before any mod is asked.

import { runAction } from "core/actions";
import { closeTab, openTab, putTabInFront, showTab } from "core/tabs";

/**
 * The glance that is open, or `null`. Only in memory: after a restart its tab is an
 * ordinary tab.
 * @type {{ glanceTabId: string, openerTabId: string } | null}
 */
let openGlance = null;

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

async function openGlanceAt(url, openerTabId) {
  if (openGlance) closeTab(openGlance.glanceTabId);
  const glanceTabId = openTab(url, { show: false, openerId: openerTabId });
  openGlance = { glanceTabId, openerTabId };
  await runAction("glance-card.openFloatingPanel");
  putTabInFront(glanceTabId);
}

async function closeGlance() {
  if (!openGlance) return;
  const { glanceTabId } = openGlance;
  openGlance = null;
  await closeCard();
  closeTab(glanceTabId);
}

async function expandGlanceIntoTab() {
  if (!openGlance) return;
  const { glanceTabId } = openGlance;
  openGlance = null;
  await closeCard();
  showTab(glanceTabId);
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
    /** For Cmd+L: an address is typed into a tab, so a glance becomes one first. */
    async focusAddressField() {
      await expandGlanceIntoTab();
      await runAction("vertical-tabs.focusAddressField");
    },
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
      if (tabId === openGlance.glanceTabId) await expandGlanceIntoTab();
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
