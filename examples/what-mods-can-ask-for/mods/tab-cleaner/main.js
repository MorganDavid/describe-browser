// Closes tabs that you haven't viewed for a week, at the start and then once a day.
// `history` remembers them, so they can be opened again.

import { runActionLater } from "core/data";
import { closeTab, getOpenTabs, getShownTab } from "core/tabs";

const DAY = 24 * 60 * 60 * 1000;
const LONGEST_UNUSED = 7 * DAY;

/** @satisfies {import("core/data").DataMod} */
const dataMod = {
  actions: { closeOldTabs },
  events: {
    "browser.onStart": closeOldTabs,
  },
  menuItems: { "Close Tabs Not Viewed for a Week": "closeOldTabs" },
};

export default dataMod;

function closeOldTabs() {
  runActionLater(DAY, "closeOldTabs");
  const oldest = Date.now() - LONGEST_UNUSED;
  const shown = getShownTab();
  for (const tab of getOpenTabs()) {
    if (tab.id !== shown?.id && (tab.lastViewedAt ?? tab.openedAt) < oldest) closeTab(tab.id);
  }
}
