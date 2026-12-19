// Decides what a new tab opens, what happens without any tab, and what text means that you type in
// the address bar. A new tab, and the window without tabs, open the search box: what you choose there
// opens in a tab. To change the search engine, edit the address below.

import { runAction } from "core/actions";
import { getOpenTabs, navigateTab, openTab, showTab } from "core/tabs";

/** What you search for replaces `WORDS`. */
const SEARCH_URL = "https://duckduckgo.com/?q=WORDS";

/** Easier to remember than its real address. `history` itself is the data mod. */
const SHORT_HISTORY_ADDRESS = /^mod:\/\/history\/?$/i;
const HISTORY_ADDRESS = "mod://history-page";

/** @satisfies {import("core/data").DataMod} */
const dataMod = {
  queries: {
    /**
     * Whether typed text is an address or something to search for.
     * @param {{ text: string }} options
     * @returns {"address" | "search"}
     */
    kindOfTypedText({ text }) {
      const url = findAddress(text.trim());
      return url === null || url === findSearch(text.trim()) ? "search" : "address";
    },
  },

  actions: {
    /** You choose what it opens, in the search box. */
    async openNewTab() {
      await runAction("search-box.openFloatingPanel");
    },

    /**
     * Opens an address, or searches for anything else. Without a tab, in a new one. A mod,
     * such as `mod://bookmarks-page`, is shown in the tab that has it already, if any.
     * @param {{ text: string, tabId?: string | null }} options
     */
    openTypedText({ text, tabId }) {
      const url = findAddress(text.trim());
      if (url === null) return;
      const open = url.startsWith("mod://") && getOpenTabs().find((tab) => tab.url === url);
      if (open) showTab(open.id);
      else if (tabId) navigateTab(tabId, url);
      else openTab(url);
    },
  },

  events: {
    "browser.onStart": openSearchBoxWithoutTabs,
    /** The window stays empty, behind the search box. */
    "tab.onClose": openSearchBoxWithoutTabs,
  },
};

export default dataMod;

async function openSearchBoxWithoutTabs() {
  if (getOpenTabs().length === 0) await runAction("search-box.openFloatingPanel");
}

/**
 * The complete address for typed text, or `null` if there is nothing to open.
 * @param {string} text
 */
function findAddress(text) {
  if (text === "") return null;
  if (SHORT_HISTORY_ADDRESS.test(text)) return HISTORY_ADDRESS;
  if (/^[a-z][a-z0-9+.-]*:\/\/\S+$/i.test(text) || /^(about|data):/i.test(text)) return text;
  const host = /^([^\s/?#:@]+|\[[0-9a-f:.]+\])(:\d{1,5})?([/?#]\S*)?$/i.exec(text)?.[1];
  // A computer at home has no certificate.
  if (host && isOnThisNetwork(host)) return `http://${text}`;
  if (host && /^[^.]+(\.[^.]+)*\.(\p{L}{2,}|xn--[a-z0-9-]+)\.?$/iu.test(host)) return `https://${text}`;
  return findSearch(text);
}

/** @param {string} text */
function findSearch(text) {
  return SEARCH_URL.replace("WORDS", () => encodeURIComponent(text));
}

/** @param {string} host */
function isOnThisNetwork(host) {
  if (/^(localhost|.+\.localhost|.+\.local)$/i.test(host) || host.startsWith("[")) return true;
  const numbers = host.split(".");
  return numbers.length === 4 && numbers.every((number) => /^\d{1,3}$/.test(number) && Number(number) < 256);
}
