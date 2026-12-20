// Remembers how your tabs are arranged: their order, folders, sections, and the pinned page of
// each pin. Any view can show that in its own way, so nothing here may depend on how it looks.
// `arrangement.js` says what the sections are. See plans/07-core-mods.md.

import { deleteItem, getAllItems as readItemsAsSaved, saveItem } from "core/data";
import { closeTab, getOpenTabs, getShownTab, navigateTab, openTab, showTab } from "core/tabs";
import {
  SECTIONS, arrange, changeSection, describeItemsForViews, dissolveFolder, findChanges, listItems,
  moveItem, placeBelowOpener,
} from "./arrangement.js";

/**
 * Closed tabs are remembered for a while. If the browser can't read its tabs one day,
 * they aren't open for that time, and their places must not be lost. Closed pins are kept always.
 */
const MOST_CLOSED_TABS = 500;

/** The IDs of closed pins that are being opened, so that two clicks open one tab. */
const pinsBeingOpened = new Set();
/**
 * A closed pin that is opening again has a new tab, before the save says so: by the ID of the
 * closed tab, the ID of the new one. Without this, the new tab is a normal tab for a moment.
 * @type {Map<string, string>}
 */
const newTabsOfOpeningPins = new Map();

/**
 * While you go through tabs in the order you viewed them: that order, kept from the first press
 * so that it doesn't change meanwhile, and which of them is chosen. `null` otherwise.
 * @type {{ order: string[], chosen: number } | null}
 */
let recentlyViewedTabsBeingChosen = null;

/** The saved items, with the new tab of each pin that is opening already in it. */
async function getAllItems() {
  const saved = await readItemsAsSaved();
  return saved.map((item) => {
    const newId = item.type === "tab" ? newTabsOfOpeningPins.get(item.tabId) : undefined;
    return newId ? { ...item, tabId: newId } : item;
  });
}

/** @satisfies {import("core/data").DataMod} */
const dataMod = {
  queries: {
    /**
     * Every tab and folder, in order: favorites, then pinned, then normal. The tabs of a folder
     * come straight after it. A closed pin has `isOpen: false`, and its `id` is that of the tab it
     * had last. A tab's `name` is the one it was given, or `null`. Each tab also has what a list
     * draws of it: see `TabItemForViews` in `arrangement.js`. All of it is from the open tabs at
     * one moment, so a view draws only this, and never joins it with `getOpenTabs()`.
     * @returns {Promise<(import("./arrangement.js").TabItemForViews | import("./arrangement.js").FolderItem)[]>}
     */
    async items() {
      const saved = await getAllItems();
      const openTabs = getOpenTabs();
      const arranged = listItems(
        arrange(saved, openTabs.map((tab) => tab.id)), readPinnedPages(saved), readNamesOfTabs(saved));
      return describeItemsForViews(arranged, openTabs);
    },
  },

  actions: {
    /** The one below in the order you see, also if its folder is closed. After the last comes the first. */
    showNextTab: () => showTabAfterSteps(1),
    showPreviousTab: () => showTabAfterSteps(-1),

    /**
     * Chooses the tab you viewed before the chosen one, and shows nothing yet. The first time,
     * the chosen one is the tab on screen. Put `showChosenTab` on letting go of the keys, as in
     * `"ctrl-tab": { "action": "tab-organizer.chooseNextRecentlyViewedTab",
     * "whenModifiersAreReleased": "tab-organizer.showChosenTab" }`. After the last comes the first.
     */
    chooseNextRecentlyViewedTab: () => chooseRecentlyViewedTabAfterSteps(1),
    /** The other way round: towards the tab you viewed last. */
    choosePreviousRecentlyViewedTab: () => chooseRecentlyViewedTabAfterSteps(-1),
    /** Shows the tab that was chosen, if it is still open, and forgets the order. */
    showChosenTab() {
      const choosing = recentlyViewedTabsBeingChosen;
      recentlyViewedTabsBeingChosen = null;
      const chosen = choosing?.order[choosing.chosen];
      if (chosen && getIdsOfOpenTabs().includes(chosen)) showTab(chosen);
    },

    /**
     * Puts a tab or folder straight after another, or first if there is no `after`. With a
     * `folder`, the tab goes in there, and gets that folder's section. Otherwise it goes in
     * `section`, or stays in its own. A tab that becomes a pin keeps the page it is on as its
     * pinned page.
     * @param {{ id: string, after?: string | null, folder?: string | null, section?: "favorites" | "pinned" | "normal" | null }} options
     */
    move: ({ id, after = null, folder = null, section = null }) =>
      changeArrangement((arrangement) => moveItem(arrangement, { id, after, folder, section: readSection(section) })),

    /**
     * Puts a tab or folder in another section: at the end of favorites or pinned, or first among
     * the normal ones. A tab leaves its folder. A folder can't be a favorite.
     * @param {{ id: string, section: "favorites" | "pinned" | "normal" }} options
     */
    setSection: ({ id, section }) =>
      changeArrangement((arrangement) => changeSection(arrangement, { id, section: readSection(section) ?? "normal" })),

    /**
     * Shows a pin. If its tab was closed, opens its pinned page in a new tab, in its place.
     * @param {{ id: string }} options
     */
    async showPin({ id }) {
      if (getIdsOfOpenTabs().includes(id)) return showTab(id);
      await openClosedPin(id);
    },

    /**
     * Loads a pin's pinned page in its tab, or opens it if its tab was closed.
     * @param {{ id: string }} options
     */
    async goBackToPinnedPage({ id }) {
      const page = readPinnedPages(await getAllItems()).get(id);
      if (!page) return;
      if (!getIdsOfOpenTabs().includes(id)) return openClosedPin(id);
      navigateTab(id, page.url);
      showTab(id);
    },

    /**
     * The page that a pin's tab is on becomes its pinned page.
     * @param {{ id: string }} options
     */
    async replacePinnedPageWithCurrent({ id }) {
      const tab = getOpenTabs().find((each) => each.id === id);
      const saved = (await getAllItems()).find((item) => item.type === "tab" && item.tabId === id);
      if (!tab || !saved || !saved.pinnedPage) return;
      await saveItem({ ...saved, pinnedPage: { url: tab.url, title: tab.title } });
    },

    /**
     * Gives a tab a name, which lists show instead of the title of its page. It stays when the page
     * changes, and when a pin is closed and opened again. An empty name takes it away again.
     * @param {{ id: string, name: string }} options
     */
    async renameTab({ id, name }) {
      const findSaved = (saved) => saved.find((item) => item.type === "tab" && item.tabId === id);
      // A new tab may not be saved yet.
      if (!findSaved(await getAllItems())) await changeArrangement(() => {});
      const saved = findSaved(await getAllItems());
      if (saved) await saveItem({ ...saved, name: String(name ?? "").trim() || null });
    },

    /**
     * Forgets a tab: a closed pin is gone, and an open tab is closed and gone, also if it was a pin.
     * @param {{ id: string }} options
     */
    async forgetTab({ id }) {
      const saved = (await getAllItems()).filter((item) => item.type === "tab" && item.tabId === id);
      await deleteItem(saved.map((item) => item.id));
      if (getIdsOfOpenTabs().includes(id)) closeTab(id);
    },

    /**
     * Goes first in its section: `normal`, unless it is `pinned`. Returns its ID.
     * @param {{ name: string, section?: "pinned" | "normal" }} options
     */
    async createFolder({ name, section = "normal" }) {
      const positions = (await getAllItems()).map((item) => item.position);
      const position = Math.min(0, ...positions) - 1;
      const inSection = section === "pinned" ? "pinned" : "normal";
      const folder = await saveItem({ type: "folder", name: readName(name), section: inSection, position });
      return folder.id;
    },

    /** @param {{ id: string, name: string }} options */
    async renameFolder({ id, name }) {
      const folder = (await getAllItems()).find((item) => item.id === id && item.type === "folder");
      if (folder) await saveItem({ ...folder, name: readName(name) });
    },

    /**
     * Never closes the tabs in it. They take its place, in its section.
     * @param {{ id: string }} options
     */
    async removeFolder({ id }) {
      await changeArrangement((arrangement) => dissolveFolder(arrangement, id));
      const isFolder = (await getAllItems()).some((item) => item.id === id && item.type === "folder");
      if (isFolder) await deleteItem(id);
    },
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
      return sortTabsByWhenViewed(getOpenTabs(), undefined)[0];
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
  const pinnedPages = readPinnedPages(saved);
  // A tab that just became a pin keeps the page it is on.
  for (const tab of getOpenTabs()) {
    if (!pinnedPages.has(tab.id)) pinnedPages.set(tab.id, { url: tab.url, title: tab.title });
  }
  await saveItem(findChanges(arrangement, saved, pinnedPages));

  const isOpen = new Set(openTabs);
  const isPin = new Set(listItems(arrangement).flatMap((item) => item.type === "tab" && item.section !== "normal" ? [item.id] : []));
  const closed = saved.filter((item) => item.type === "tab" && !isOpen.has(item.tabId) && !isPin.has(item.tabId));
  // The ones that were first arranged longest ago go first.
  await deleteItem(closed.slice(0, -MOST_CLOSED_TABS).map((item) => item.id));
}

/**
 * Opens a closed pin's page in a new tab, which takes its place.
 * @param {string} id
 */
async function openClosedPin(id) {
  if (pinsBeingOpened.has(id)) return;
  const saved = (await getAllItems()).find((item) => item.type === "tab" && item.tabId === id);
  if (!saved?.pinnedPage) return;
  pinsBeingOpened.add(id);
  try {
    const newId = openTab(saved.pinnedPage.url);
    newTabsOfOpeningPins.set(id, newId);
    pinsBeingOpened.add(newId);
    try {
      await saveItem({ ...saved, tabId: newId });
    } finally {
      newTabsOfOpeningPins.delete(id);
      pinsBeingOpened.delete(newId);
    }
  } finally {
    pinsBeingOpened.delete(id);
  }
}

/**
 * The pinned page of each tab that has one, by the ID of the tab.
 * @param {import("./arrangement.js").SavedItem[]} saved
 */
function readPinnedPages(saved) {
  /** @type {Map<string, import("./arrangement.js").PinnedPage>} */
  const pages = new Map();
  for (const item of saved) {
    if (item.type === "tab" && item.pinnedPage) pages.set(item.tabId, item.pinnedPage);
  }
  return pages;
}

/**
 * The name of each tab that was given one, by the ID of the tab.
 * @param {import("./arrangement.js").SavedItem[]} saved
 */
function readNamesOfTabs(saved) {
  /** @type {Map<string, string>} */
  const names = new Map();
  for (const item of saved) {
    if (item.type === "tab" && item.name) names.set(item.tabId, item.name);
  }
  return names;
}

/** @param {number} steps */
async function showTabAfterSteps(steps) {
  const items = listItems(arrange(await getAllItems(), getIdsOfOpenTabs()));
  const tabs = items.filter((item) => item.type === "tab" && item.isOpen);
  const index = tabs.findIndex((tab) => tab.id === getShownTab()?.id);
  if (index !== -1) showTab(tabs[(index + steps + tabs.length) % tabs.length].id);
}

/**
 * Moves the choice through the tabs in the order you viewed them. A tab closed meanwhile is
 * skipped.
 * @param {number} steps 1 or -1
 */
function chooseRecentlyViewedTabAfterSteps(steps) {
  const shown = getShownTab()?.id;
  // Another tab came on screen, so this is a new start.
  if (recentlyViewedTabsBeingChosen?.order[0] !== shown) {
    recentlyViewedTabsBeingChosen = { order: sortTabsByWhenViewed(getOpenTabs(), shown), chosen: 0 };
  }
  const choosing = recentlyViewedTabsBeingChosen;
  const isOpen = new Set(getIdsOfOpenTabs());
  const count = choosing.order.length;
  for (let step = 1; step <= count; step += 1) {
    const index = (((choosing.chosen + steps * step) % count) + count) % count;
    if (isOpen.has(choosing.order[index])) {
      choosing.chosen = index;
      return;
    }
  }
}

/**
 * The IDs of the tabs, the one on screen first, then the one you viewed last, and so on. One
 * that was never viewed comes after those that were, the newest first.
 * @param {readonly import("core/tabs").Tab[]} tabs
 * @param {string | undefined} shown
 */
function sortTabsByWhenViewed(tabs, shown) {
  const lastViewed = (/** @type {import("core/tabs").Tab} */ tab) => tab.lastViewedAt ?? 0;
  const sorted = [...tabs].sort((a, b) => lastViewed(b) - lastViewed(a) || b.openedAt - a.openedAt);
  const ids = sorted.map((tab) => tab.id);
  return shown && ids.includes(shown) ? [shown, ...ids.filter((id) => id !== shown)] : ids;
}

function getIdsOfOpenTabs() {
  return getOpenTabs().map((tab) => tab.id);
}

/** @returns {"favorites" | "pinned" | "normal" | null} Anything else is `null`. */
function readSection(section) {
  return SECTIONS.includes(section) ? section : null;
}

/** @param {string} name */
function readName(name) {
  return String(name).trim() || "Folder";
}
