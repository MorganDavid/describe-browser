// Adds a reminder to the menu bar. It is forgotten when the browser quits.

import { runActionLater } from "core/data";
import { showNotification } from "core/notifications";
import { getShownTab } from "core/tabs";

const MINUTES = 10;

/** @satisfies {import("core/data").DataMod} */
const dataMod = {
  actions: {
    remindMeLater() {
      const tab = getShownTab();
      const about = tab ? tab.title || tab.url : "You wanted to remember something.";
      runActionLater(MINUTES * 60_000, "remind", { about });
    },

    /** @param {{ about: string }} options */
    async remind({ about }) {
      await showNotification({ title: "Reminder", text: about });
    },
  },

  menuItems: {
    [`Remind Me of This Page in ${MINUTES} Minutes`]: "remindMeLater",
  },
};

export default dataMod;
