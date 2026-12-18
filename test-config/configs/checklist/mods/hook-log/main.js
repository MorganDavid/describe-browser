// Writes down every hook, so that you can see them happen. `hook-log-panel` shows the list.

import { deleteItem, getAllItems, saveItem } from "core/data";
import { getOpenTabs } from "core/tabs";

const MOST_LINES = 200;
/** The addresses of the test pages are very long, because the whole page is in them. */
const LONGEST_TEXT = 80;

/** @typedef {{ id: string, at: number, name: string, details: string }} Line */

/** @satisfies {import("core/data").DataMod} */
const dataMod = {
  queries: { list: readLines },

  actions: {
    clear: async () => deleteItem((await readLines()).map(({ id }) => id)),
  },

  events: {
    "browser.onStart": () => note("browser.onStart", {}),
    "tab.onOpen": ({ tab, openedBy }) => note("tab.onOpen", { url: tab.url, openedBy }),
    "tab.onShow": ({ tabId }) => note("tab.onShow", { title: findTitle(tabId) }),
    "tab.onClose": ({ tab, closedBy, wasShown }) =>
      note("tab.onClose", { title: tab.title || tab.url, closedBy, wasShown }),
    "tab.onUnload": ({ tabId, because }) => note("tab.onUnload", { title: findTitle(tabId), because }),
    "link.onPress": ({ url, modifiers, mouseButton, where }) =>
      note("link.onPress", { where, url, modifiers, mouseButton }),
    "page.onNavigate": ({ url }) => note("page.onNavigate", { url }),
    "page.onLoad": ({ url, title, milliseconds }) =>
      note("page.onLoad", { milliseconds, title, url }),
    "page.onLoadFail": ({ url, problem }) => note("page.onLoadFail", { problem, url }),
    "download.onStart": ({ download: { fileName, bytes, url } }) =>
      note("download.onStart", { fileName, bytes, url }),
    "download.onFinish": ({ download: { file, bytes, url } }) =>
      note("download.onFinish", { file, bytes, url }),
    "download.onFail": ({ download: { fileName, url }, problem }) =>
      note("download.onFail", { problem, fileName, url }),
  },
};

export default dataMod;

/**
 * @param {string} name
 * @param {object} details
 */
async function note(name, details) {
  await saveItem({ at: Date.now(), name, details: JSON.stringify(details, shorten) });
  const tooOld = (await readLines()).slice(MOST_LINES);
  if (tooOld.length > 0) await deleteItem(tooOld.map(({ id }) => id));
}

/**
 * The newest first.
 * @returns {Promise<Line[]>}
 */
async function readLines() {
  const lines = /** @type {Line[]} */ (await getAllItems());
  return lines.reverse();
}

/**
 * @param {string} _name
 * @param {unknown} value
 */
function shorten(_name, value) {
  const isLong = typeof value === "string" && value.length > LONGEST_TEXT;
  return isLong ? `${value.slice(0, LONGEST_TEXT)}…` : value;
}

/** @param {string} tabId */
function findTitle(tabId) {
  const tab = getOpenTabs().find(({ id }) => id === tabId);
  return tab?.title || tab?.url || "a tab that has closed";
}
