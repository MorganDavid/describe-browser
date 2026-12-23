// Decides what opens in a new tab, and what text means that you type in the address
// bar. To change the start page or the search engine, copy this folder to
// `configs/<the config in use>/mods/tab-opener/` in your setup folder, and edit the addresses below.

import { runAction } from "core/actions";
import { getOpenTabs, navigateTab, openTab, showTab } from "core/tabs";

/** A blank page: the mod `new-tab`. `horizontal-tabs` opens it too, for Cmd+N. */
const START_URL = "mod://new-tab";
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
    /** There is never more than one: if one is open, you go there. */
    async openNewTab() {
      const open = getOpenTabs().find((tab) => tab.url === START_URL);
      if (!open) return void openTab(START_URL);
      showTab(open.id);
      // The mod `new-tab` asks for this only once, when its tab is first on screen.
      await runAction("horizontal-tabs.startTypingInNewTab");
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
    "browser.onStart": openStartPageWithoutTabs,
    /** Otherwise the window would say “No tab open”. */
    "tab.onClose": openStartPageWithoutTabs,
  },
};

export default dataMod;

function openStartPageWithoutTabs() {
  if (getOpenTabs().length === 0) openTab(START_URL);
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
