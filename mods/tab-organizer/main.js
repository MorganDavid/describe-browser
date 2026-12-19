// Remembers how your tabs are arranged: their order, folders and pins. Any view can
// show that in its own way, so nothing here may depend on how it looks. See
// plans/07-core-mods.md.

import { deleteItem, getAllItems, saveItem } from "core/data";
import { getOpenTabs, getShownTab, showTab } from "core/tabs";
import {
  arrange, dissolveFolder, findChanges, listItems, moveItem, pinTab, placeBelowOpener,
} from "./arrangement.js";

/**
 * Closed tabs are remembered for a while. If the browser can't read its tabs one day,
 * they aren't open for that time, and their places must not be lost.
 */
const MOST_CLOSED_TABS = 500;

/** @satisfies {import("core/data").DataMod} */
const dataMod = {
  queries: {
    /** Every open tab and every folder, in order. */
    async items() {
      const saved = await getAllItems();
      return listItems(arrange(saved, getIdsOfOpenTabs()));
    },
  },

  actions: {
    /** The one below in the order you see, also if its folder is closed. After the last comes the first. */
    showNextTab: () => showTabAfterSteps(1),
    showPreviousTab: () => showTabAfterSteps(-1),

    /**
     * Puts a tab or folder straight after another, or first if there is no `after`.
     * With a `folder`, the tab goes in there.
     * @param {{ id: string, after?: string | null, folder?: string | null }} options
     */
    move: ({ id, after = null, folder = null }) =>
      changeArrangement((arrangement) => moveItem(arrangement, { id, after, folder })),

    /**
     * Goes before everything that isn't pinned. Returns its ID.
     * @param {{ name: string }} options
     */
    async createFolder({ name }) {
      const positions = (await getAllItems()).map((item) => item.position);
      const position = Math.min(0, ...positions) - 1;
      const folder = await saveItem({ type: "folder", name: readName(name), position });
      return folder.id;
    },

    /** @param {{ id: string, name: string }} options */
    async renameFolder({ id, name }) {
      const folder = (await getAllItems()).find((item) => item.id === id && item.type === "folder");
      if (folder) await saveItem({ ...folder, name: readName(name) });
    },

    /**
     * Never closes the tabs in it. They take its place.
     * @param {{ id: string }} options
     */
    async removeFolder({ id }) {
      await changeArrangement((arrangement) => dissolveFolder(arrangement, id));
      const isFolder = (await getAllItems()).some((item) => item.id === id && item.type === "folder");
      if (isFolder) await deleteItem(id);
    },

    /**
     * A pinned tab goes after the other pinned ones, and leaves its folder.
     * @param {{ tabId: string, on: boolean }} options
     */
    setPinned: ({ tabId, on }) =>
      changeArrangement((arrangement) => pinTab(arrangement, { tabId, on })),
  },

  events: {
    /** A tab that was opened from another goes below it. Any other goes at the end. */
    async "tab.onOpen"({ tab }) {
      if (!tab.openerId) return;
      const openers = new Map(getOpenTabs().map((tab) => [tab.id, tab.openerId]));
      await changeArrangement((arrangement) => placeBelowOpener(arrangement, tab.id, openers));
    },
  },

  decisions: {
    /** The browser doesn't know Cmd+click. These rules are all there is. */
    "link.onPressDecision"({ url, modifiers, mouseButton }) {
      if (modifiers.includes("cmd") && modifiers.includes("shift")) return { where: "newTab", url };
      if (modifiers.includes("cmd") || mouseButton === "middle") return { where: "backgroundTab", url };
    },

    /** The most recently viewed one. Change this to go to the tab below, or to the opener. */
    "tab.onCloseDecision"() {
      const lastUsed = (/** @type {import("core/tabs").Tab} */ tab) => tab.lastViewedAt ?? 0;
      const [next] = [...getOpenTabs()].sort((a, b) => lastUsed(b) - lastUsed(a) || b.openedAt - a.openedAt);
      return next?.id;
    },
  },
};

export default dataMod;

/** @param {(arrangement: import("./arrangement.js").Arrangement) => void} change */
async function changeArrangement(change) {
  const saved = await getAllItems();
  const openTabs = getIdsOfOpenTabs();
  const arrangement = arrange(saved, openTabs);
  change(arrangement);
  await saveItem(findChanges(arrangement, saved));

  const isOpen = new Set(openTabs);
  const closed = saved.filter((item) => item.type === "tab" && !isOpen.has(item.tabId));
  // The ones that were first arranged longest ago go first.
  await deleteItem(closed.slice(0, -MOST_CLOSED_TABS).map((item) => item.id));
}

/** @param {number} steps */
async function showTabAfterSteps(steps) {
  const items = listItems(arrange(await getAllItems(), getIdsOfOpenTabs()));
  const tabs = items.filter((item) => item.type === "tab");
  const index = tabs.findIndex((tab) => tab.id === getShownTab()?.id);
  if (index !== -1) showTab(tabs[(index + steps + tabs.length) % tabs.length].id);
}

function getIdsOfOpenTabs() {
  return getOpenTabs().map((tab) => tab.id);
}

/** @param {string} name */
function readName(name) {
  return String(name).trim() || "Folder";
}
