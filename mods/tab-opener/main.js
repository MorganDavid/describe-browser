// Decides what opens in a new tab. To change the start page, copy this folder to
// `mods/tab-opener/` in your setup folder, and edit START_URL.

import { getOpenTabs, openTab } from "core/tabs";

/** Cmd+T doesn't use this yet. See "Later: shortcuts" in docs/12-hooks-plan.md. */
const START_URL = "https://duckduckgo.com/";

/** @satisfies {import("core/data").DataMod} */
const dataMod = {
  actions: {
    openNewTab() {
      openTab(START_URL);
    },
  },

  events: {
    "browser.onStart"() {
      if (getOpenTabs().length === 0) openTab(START_URL);
    },
  },
};

export default dataMod;
