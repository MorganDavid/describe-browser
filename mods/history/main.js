// Remembers the pages that you visited, and the tabs that you closed, so that they can
// be opened again. It never draws: any view can show this in its own way.
//
// Searching runs at each key typed, so the visits are read once, at start, and kept here.
// Each change is saved and made to the copy too.

import { deleteItem, getAllItems, getItem, saveItem } from "core/data";
import { openTab } from "core/tabs";

const MOST_CLOSED_TABS = 100;
/** Each is kept in memory, and searched at each key typed. */
const MOST_VISITS = 5_000;
/** Old ones go in groups. */
const VISITS_BETWEEN_CLEANING = 100;
/** A visit counts half as much for a page after each of these. */
const MILLISECONDS_TO_HALVE_A_VISIT = 7 * 24 * 60 * 60 * 1000;

/**
 * @typedef {{ id: string, type: "closedTab", url: string, title: string, closedAt: number }} ClosedTab
 * @typedef {{ id: string, type: "visit", url: string, title: string, visitedAt: number }} Visit
 * @typedef {{ url: string, title: string, visits: number, lastVisitedAt: number }} Page
 * @typedef {Page & { score: number, searchableText: string }} PageWithScore
 */

/**
 * The last visit in each tab, which gets its title later. After a restart or a save of
 * this file it is empty, and then only titles are missed.
 * @type {Map<string, { id: string, url: string }>}
 */
const lastVisits = new Map();
let visitsSinceCleaning = 0;

/** The saved visits, in the order they were made. @type {Visit[]} */
let visits = [];
/** By address without `#`. @type {Map<string, PageWithScore>} */
let pagesByAddress = new Map();
/** The highest score first, so that a search can stop after enough. @type {PageWithScore[]} */
let pagesWithBestFirst = [];
/** @type {Promise<void> | null} */
let loadingVisits = null;

/** @satisfies {import("core/data").DataMod} */
const dataMod = {
  queries: {
    /** The ones closed last come first. */
    closedTabs: async () => (await readClosedTabs()).reverse(),

    /**
     * The pages you visited, the last one first. With `search`, only those with every
     * word of it in their title or address.
     * @param {{ search?: string, limit?: number }} [options]
     * @returns {Promise<Visit[]>}
     */
    async visits({ search = "", limit = 200 } = {}) {
      await loadVisitsOnce();
      const words = splitIntoWords(search);
      const found = [];
      for (let place = visits.length - 1; place >= 0 && found.length < limit; place -= 1) {
        const visit = visits[place];
        if (hasEveryWord(`${visit.title} ${visit.url}`.toLowerCase(), words)) found.push(visit);
      }
      return found;
    },

    /**
     * Each page once, with how often it was visited. Those visited most, and most lately,
     * come first. With `search`, only those with every word of it in their title or address.
     * An address with `#…` is the same page.
     * @param {{ search?: string, limit?: number }} [options]
     * @returns {Promise<Page[]>}
     */
    async pages({ search = "", limit = 100 } = {}) {
      await loadVisitsOnce();
      const words = splitIntoWords(search);
      const found = [];
      for (const page of pagesWithBestFirst) {
        if (found.length === limit) break;
        if (!hasEveryWord(page.searchableText, words)) continue;
        const { url, title, visits, lastVisitedAt } = page;
        found.push({ url, title, visits, lastVisitedAt });
      }
      return found;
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
      await loadVisitsOnce();
      const items = /** @type {(Visit | ClosedTab)[]} */ (await getAllItems());
      await deleteItem(items.filter((item) => !url || item.url === url).map(({ id }) => id));
      lastVisits.clear();
      visits = url ? visits.filter((visit) => visit.url !== url) : [];
      countPagesAgain();
    },
  },

  events: {
    "browser.onStart": forgetOldVisits,

    async "page.onNavigate"({ tabId, url }) {
      // Not an empty page, or one that is in its own address, which can be very long.
      if (!/^(https?|file):/.test(url)) return;
      await loadVisitsOnce();
      const visit = await saveItem({ type: /** @type {const} */ ("visit"), url, title: "", visitedAt: Date.now() });
      visits.push(visit);
      addToItsPage(visit);
      lastVisits.set(tabId, { id: visit.id, url });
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
 * Wait for it before reading or changing the copy. `core/data` works only while answering,
 * so this starts with the first query, action or event, and not when the file runs.
 */
function loadVisitsOnce() {
  loadingVisits ??= loadVisits().catch((error) => {
    loadingVisits = null;
    throw error;
  });
  return loadingVisits;
}

/** Only the newest, so that this works however many there are. */
async function loadVisits() {
  const newest = MOST_VISITS + VISITS_BETWEEN_CLEANING + MOST_CLOSED_TABS;
  const items = /** @type {(Visit | ClosedTab)[]} */ (await getAllItems({ newest }));
  visits = /** @type {Visit[]} */ (items.filter(({ type }) => type === "visit"));
  countPagesAgain();
}

/**
 * In the order they were closed.
 * @returns {Promise<ClosedTab[]>}
 */
async function readClosedTabs() {
  return (await getAllItems()).filter(({ type }) => type === "closedTab");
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
  await loadVisitsOnce();
  const visit = await getItem(last.id);
  if (!visit || visit.title === title) return;
  const saved = await saveItem({ ...visit, title });
  for (let place = visits.length - 1; place >= 0; place -= 1) {
    if (visits[place].id !== saved.id) continue;
    visits[place] = saved;
    break;
  }
  const page = pagesByAddress.get(withoutFragment(url));
  if (page) giveTitle(page, title);
}

async function forgetOldVisits() {
  await loadVisitsOnce();
  visitsSinceCleaning = 0;
  const old = visits.slice(0, -MOST_VISITS);
  if (old.length === 0) return;
  await deleteItem(old.map(({ id }) => id));
  visits = visits.slice(-MOST_VISITS);
  countPagesAgain();
}

/** From all the visits in memory. */
function countPagesAgain() {
  pagesByAddress = new Map();
  for (const visit of visits) countVisit(findOrAddPage(visit.url), visit);
  pagesWithBestFirst = [...pagesByAddress.values()].sort((one, other) => other.score - one.score);
}

/** @param {Visit} visit */
function addToItsPage(visit) {
  const page = findOrAddPage(visit.url);
  const place = pagesWithBestFirst.indexOf(page);
  if (place !== -1) pagesWithBestFirst.splice(place, 1);
  countVisit(page, visit);
  // Before the first one with a lower score.
  let low = 0;
  let high = pagesWithBestFirst.length;
  while (low < high) {
    const middle = (low + high) >> 1;
    if (pagesWithBestFirst[middle].score >= page.score) low = middle + 1;
    else high = middle;
  }
  pagesWithBestFirst.splice(low, 0, page);
}

/** @param {string} url */
function findOrAddPage(url) {
  const address = withoutFragment(url);
  let page = pagesByAddress.get(address);
  if (!page) {
    page = { url: address, title: "", visits: 0, lastVisitedAt: 0, score: -Infinity, searchableText: "" };
    giveTitle(page, "");
    pagesByAddress.set(address, page);
  }
  return page;
}

/**
 * Each visit adds `2 ** (visitedAt / MILLISECONDS_TO_HALVE_A_VISIT)`, so one a week older counts
 * half as much. The score is the `log2` of that sum: it never has to be worked out again, and
 * the order stays right as time passes.
 * @param {PageWithScore} page
 * @param {Visit} visit
 */
function countVisit(page, visit) {
  page.visits += 1;
  page.lastVisitedAt = Math.max(page.lastVisitedAt, visit.visitedAt);
  page.score = addInLog2(page.score, visit.visitedAt / MILLISECONDS_TO_HALVE_A_VISIT);
  if (visit.title) giveTitle(page, visit.title);
}

/**
 * `log2(2 ** one + 2 ** other)`, without numbers too big for JavaScript.
 * @param {number} one
 * @param {number} other
 */
function addInLog2(one, other) {
  const higher = Math.max(one, other);
  if (higher === -Infinity) return higher;
  return higher + Math.log2(1 + 2 ** (Math.min(one, other) - higher));
}

/**
 * @param {PageWithScore} page
 * @param {string} title
 */
function giveTitle(page, title) {
  page.title = title;
  page.searchableText = `${title} ${page.url}`.toLowerCase();
}

/** @param {string} url */
function withoutFragment(url) {
  const place = url.indexOf("#");
  return place === -1 ? url : url.slice(0, place);
}

/** @param {string} search */
function splitIntoWords(search) {
  return search.toLowerCase().split(/\s+/).filter(Boolean);
}

/**
 * @param {string} text In lower case.
 * @param {string[]} words
 */
function hasEveryWord(text, words) {
  return words.every((word) => text.includes(word));
}
