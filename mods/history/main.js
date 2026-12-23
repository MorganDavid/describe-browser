// Remembers the pages that you visited, and the tabs that you closed, so that they can
// be opened again. It never draws: any view can show this in its own way.

import { deleteItem, getAllItems, getItem, saveItem } from "core/data";
import { openTab } from "core/tabs";

const MOST_CLOSED_TABS = 100;
/** The browser gives a data mod at most 10,000 items at once, and each costs a little time. */
const MOST_VISITS = 5_000;
/** Reading everything after each visit would be slow, so old ones go in groups. */
const VISITS_BETWEEN_CLEANING = 100;

/**
 * @typedef {{ id: string, type: "closedTab", url: string, title: string, closedAt: number }} ClosedTab
 * @typedef {{ id: string, type: "visit", url: string, title: string, visitedAt: number }} Visit
 */

/**
 * The last visit in each tab, which gets its title later. After a restart or a save of
 * this file it is empty, and then only titles are missed.
 * @type {Map<string, { id: string, url: string }>}
 */
const lastVisits = new Map();
let visitsSinceCleaning = 0;

/** @satisfies {import("core/data").DataMod} */
const dataMod = {
  queries: {
    /** The ones closed last come first. */
    closedTabs: async () => (await readClosedTabs()).reverse(),

    /**
     * The pages you visited, the last one first. With `search`, only those with every
     * word of it in their title or address.
     * @param {{ search?: string, limit?: number }} [options]
     */
    async visits({ search = "", limit = 200 } = {}) {
      const words = search.toLowerCase().split(/\s+/).filter(Boolean);
      const found = (await readVisits()).reverse().filter(({ title, url }) => {
        const text = `${title} ${url}`.toLowerCase();
        return words.every((word) => text.includes(word));
      });
      return found.slice(0, limit);
    },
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

    /** Forgets every visit to this address, or all visits and closed tabs if there is none.
     * @param {{ url?: string }} [options]
     */
    async forget({ url } = {}) {
      const items = /** @type {(Visit | ClosedTab)[]} */ (await getAllItems());
      await deleteItem(items.filter((item) => !url || item.url === url).map(({ id }) => id));
      lastVisits.clear();
    },
  },

  events: {
    "browser.onStart": forgetOldVisits,

    async "page.onNavigate"({ tabId, url }) {
      // Not an empty page, or one that is in its own address, which can be very long.
      if (!/^(https?|file):/.test(url)) return;
      const { id } = await saveItem({ type: "visit", url, title: "", visitedAt: Date.now() });
      lastVisits.set(tabId, { id, url });
      visitsSinceCleaning += 1;
      if (visitsSinceCleaning >= VISITS_BETWEEN_CLEANING) await forgetOldVisits();
    },

    /** Only now does the page have its title. */
    async "page.onLoad"({ tabId, url, title }) {
      await saveTitle(tabId, url, title);
    },

    async "tab.onClose"({ tab }) {
      await saveTitle(tab.id, tab.url, tab.title);
      lastVisits.delete(tab.id);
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

/**
 * In the order you made them.
 * @returns {Promise<Visit[]>}
 */
async function readVisits() {
  return (await getAllItems()).filter(({ type }) => type === "visit");
}

/**
 * Does nothing if the tab has gone on to another page.
 * @param {string} tabId
 * @param {string} url
 * @param {string} title
 */
async function saveTitle(tabId, url, title) {
  const last = lastVisits.get(tabId);
  if (!title || last?.url !== url) return;
  const visit = await getItem(last.id);
  if (visit && visit.title !== title) await saveItem({ ...visit, title });
}

async function forgetOldVisits() {
  visitsSinceCleaning = 0;
  const visits = await readVisits();
  await deleteItem(visits.slice(0, -MOST_VISITS).map(({ id }) => id));
}
