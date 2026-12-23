// Remembers the tabs that you closed, so that they can be opened again.

import { deleteItem, getAllItems, saveItem } from "core/data";
import { openTab } from "core/tabs";

const MOST_CLOSED_TABS = 100;

/**
 * @typedef {{ id: string, type: "closedTab", url: string, title: string, closedAt: number }} ClosedTab
 */

/** @satisfies {import("core/data").DataMod} */
const dataMod = {
  queries: {
    /** The ones closed last come first. */
    closedTabs: async () => (await readClosedTabs()).reverse(),
  },

  actions: {
    /** Returns whether there was one. */
    async reopenLastClosedTab() {
      const last = (await readClosedTabs()).at(-1);
      if (!last) return false;
      // First, so that an address which can't be opened isn't in the way forever.
      await deleteItem(last.id);
      openTab(last.url);
      return true;
    },
  },

  events: {
    async "tab.onClose"({ tab }) {
      if (tab.url === "" || tab.url === "about:blank") return;
      await saveItem({ type: "closedTab", url: tab.url, title: tab.title, closedAt: Date.now() });
      const closedTabs = await readClosedTabs();
      await deleteItem(closedTabs.slice(0, -MOST_CLOSED_TABS).map(({ id }) => id));
    },
  },
};

export default dataMod;

/**
 * In the order they were closed.
 * @returns {Promise<ClosedTab[]>}
 */
async function readClosedTabs() {
  return (await getAllItems()).filter(({ type }) => type === "closedTab");
}
