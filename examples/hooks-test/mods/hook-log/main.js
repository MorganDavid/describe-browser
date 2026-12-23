// Writes down every hook, so that you can see them happen. `hook-log-panel` shows the list.
// It also has an opinion about two things, to try the decisions. Change them and save.

import { deleteItem, getAllItems, saveItem } from "core/data";
import { getOpenTabs } from "core/tabs";

const MOST_LINES = 200;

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
    "link.onPress": ({ url, modifiers, mouseButton, where }) =>
      note("link.onPress", { where, url, modifiers, mouseButton }),
    "page.onNavigate": ({ url }) => note("page.onNavigate", { url }),
    "page.onLoad": ({ url, title, milliseconds }) =>
      note("page.onLoad", { milliseconds, title, url }),
    "page.onLoadFail": ({ url, problem }) => note("page.onLoadFail", { problem, url }),
  },

  decisions: {
    /** Cmd+click shows the new tab at once. The shipped rule opens it in the background. */
    "link.onPressDecision"({ url, modifiers }) {
      if (modifiers.includes("cmd")) return { where: "newTab", url };
    },

    /** After closing a tab, go to the first one in the order they were opened. */
    "tab.onCloseDecision"({ closingTab }) {
      return getOpenTabs().find(({ id }) => id !== closingTab.id)?.id;
    },
  },
};

export default dataMod;

/**
 * @param {string} name
 * @param {object} details
 */
async function note(name, details) {
  await saveItem({ at: Date.now(), name, details: JSON.stringify(details) });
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

/** @param {string} tabId */
function findTitle(tabId) {
  const tab = getOpenTabs().find(({ id }) => id === tabId);
  return tab?.title || tab?.url || "a tab that has closed";
}
