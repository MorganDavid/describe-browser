// Remembers how your tabs are arranged: their order, folders, sections, and the pinned page of
// each pin. Any view can show that in its own way, so nothing here may depend on how it looks.
// `arrangement.js` says what the sections are. See plans/07-core-mods.md.

import { deleteItem, getAllItems as readItemsAsSaved, saveItem } from "core/data";
import { copyTextToClipboard } from "core/clipboard";
import { closeTab, getOpenTabs, getShownTab, getTabInFront, navigateTab, openTab, showTab } from "core/tabs";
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
 * The IDs of tabs, the one viewed last first. Tabs shown only while going through them with
 * Ctrl+Tab don't count, so this, and not `lastViewedAt`, is the order. Empty after a start: then
 * `lastViewedAt` fills it.
 * @type {string[]}
 */
let tabIdsInOrderOfViewing = [];

/**
 * While you go through tabs in the order you viewed them: that order, kept from the first press
 * so that it doesn't change meanwhile, and which of them is on screen. `null` otherwise.
 * @type {{ order: string[], shown: number } | null}
 */
let recentlyViewedTabsBeingGoneThrough = null;

/**
 * The tabs this mod showed while going through them, whose `tab.onShow` hasn't come yet. Those
 * aren't views, even if they come after letting go.
 * @type {string[]}
 */
const tabIdsShownWhileGoingThrough = [];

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
     * had last. A tab's `name` is the one it was given, or `null`. A tab with `isLeftOutOfTabLists`
     * isn't there, though it has its place. Each tab also has what a list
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
     * Puts the address of the tab in front on the clipboard: the one that Cmd+W and Cmd+R are
     * about, and that an address bar shows. Nothing without a tab.
     */
    copyAddressOfTabInFront() {
      const tab = getTabInFront();
      if (tab?.url) copyTextToClipboard(tab.url);
    },

    /**
     * Shows the tab you viewed before the one on screen. Pressed again before
     * `stopGoingThroughRecentlyViewedTabs`, it goes further back in the same order, and the
     * tabs it passes don't count as viewed. Put that on letting go of the keys, as in
     * `"ctrl-tab": { "action": "tab-organizer.showNextRecentlyViewedTab",
     * "whenModifiersAreReleased": "tab-organizer.stopGoingThroughRecentlyViewedTabs" }`.
     * After the last comes the first.
     */
    showNextRecentlyViewedTab: () => showRecentlyViewedTabAfterSteps(1),
    /** The other way round: towards the tab you viewed last. */
    showPreviousRecentlyViewedTab: () => showRecentlyViewedTabAfterSteps(-1),
    /**
     * The tab on screen counts as viewed last, and the one you started from second. The next
     * `showNextRecentlyViewedTab` starts again from the tab on screen.
     */
    stopGoingThroughRecentlyViewedTabs() {
      if (!recentlyViewedTabsBeingGoneThrough) return;
      const { order, shown } = recentlyViewedTabsBeingGoneThrough;
      recentlyViewedTabsBeingGoneThrough = null;
      const stoppedOn = order[shown];
      tabIdsInOrderOfViewing = [stoppedOn, ...order.filter((id) => id !== stoppedOn)];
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

    /** The tab counts as viewed last, unless Ctrl+Tab only passed it. */
    "tab.onShow"({ tabId }) {
      const index = tabIdsShownWhileGoingThrough.indexOf(tabId);
      if (index !== -1) {
        tabIdsShownWhileGoingThrough.splice(0, index + 1);
        return;
      }
      tabIdsInOrderOfViewing = [tabId, ...tabIdsInOrderOfViewing.filter((id) => id !== tabId)];
    },

    "tab.onClose"({ tab }) {
      tabIdsInOrderOfViewing = tabIdsInOrderOfViewing.filter((id) => id !== tab.id);
    },
  },

  decisions: {
    /** The browser doesn't know Cmd+click. These rules are all there is. */
    "link.onPressDecision"({ url, modifiers, mouseButton }) {
      if (modifiers.includes("cmd") && modifiers.includes("shift")) return { where: "newTab", url };
      if (modifiers.includes("cmd") || mouseButton === "middle") return { where: "backgroundTab", url };
    },

    /**
     * The most recently viewed one, of those in tab lists. Change this to go to the tab below, or
     * to the opener.
     */
    "tab.onCloseDecision"({ closingTab }) {
      return readTabIdsInOrderOfViewing().find((id) => id !== closingTab.id);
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

/**
 * Among the tabs of lists, so never one with `isLeftOutOfTabLists`.
 * @param {number} steps
 */
async function showTabAfterSteps(steps) {
  const items = listItems(arrange(await getAllItems(), getIdsOfOpenTabs()));
  const leftOut = new Set(getOpenTabs().flatMap((tab) => tab.isLeftOutOfTabLists ? [tab.id] : []));
  const tabs = items.filter((item) => item.type === "tab" && item.isOpen && !leftOut.has(item.id));
  const index = tabs.findIndex((tab) => tab.id === getShownTab()?.id);
  if (index !== -1) showTab(tabs[(index + steps + tabs.length) % tabs.length].id);
}

/**
 * Shows the next tab in the order you viewed them, kept from the first press. A tab closed
 * meanwhile is skipped.
 * @param {number} steps 1 or -1
 */
function showRecentlyViewedTabAfterSteps(steps) {
  const shown = getShownTab()?.id;
  const goingThrough = recentlyViewedTabsBeingGoneThrough;
  // Another tab came on screen, such as by a click, so this is a new start.
  if (!goingThrough || goingThrough.order[goingThrough.shown] !== shown) {
    recentlyViewedTabsBeingGoneThrough = { order: readTabIdsInOrderOfViewing(), shown: 0 };
  }
  const going = /** @type {{ order: string[], shown: number }} */ (recentlyViewedTabsBeingGoneThrough);
  const isOpen = new Set(getIdsOfOpenTabs());
  const count = going.order.length;
  for (let step = 1; step < count; step += 1) {
    const index = (((going.shown + steps * step) % count) + count) % count;
    const id = going.order[index];
    if (isOpen.has(id) && id !== shown) {
      going.shown = index;
      tabIdsShownWhileGoingThrough.push(id);
      showTab(id);
      return;
    }
  }
}

/**
 * The IDs of the open tabs in tab lists, so never one with `isLeftOutOfTabLists`: the one on
 * screen first, then the one you viewed last, and so on.
 * A tab this mod hasn't seen on screen, such as after a start, goes by its `lastViewedAt`, and
 * one never viewed comes last, the newest first.
 */
function readTabIdsInOrderOfViewing() {
  const openTabs = getOpenTabs().filter((tab) => !tab.isLeftOutOfTabLists);
  const isOpen = new Set(openTabs.map((tab) => tab.id));
  const known = tabIdsInOrderOfViewing.filter((id) => isOpen.has(id));
  const lastViewed = (/** @type {import("core/tabs").Tab} */ tab) => tab.lastViewedAt ?? 0;
  const unknown = openTabs
    .filter((tab) => !known.includes(tab.id))
    .sort((a, b) => lastViewed(b) - lastViewed(a) || b.openedAt - a.openedAt)
    .map((tab) => tab.id);
  const ids = [...known, ...unknown];
  const shown = getShownTab()?.id;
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
