// Remembers your favorite pages. It never draws: `horizontal-tabs` has the menus that show them.

import { deleteItem, getAllItems, saveItem } from "core/data";

/** @typedef {{ id: string, url: string, title: string }} Favorite */

/** @satisfies {import("core/data").DataMod} */
const dataMod = {
  queries: {
    /** @returns {Promise<Favorite[]>} */
    async list() {
      const favorites = /** @type {Favorite[]} */ (await getAllItems());
      return favorites.sort((one, other) => one.title.localeCompare(other.title));
    },
  },

  actions: {
    /** Adding a page twice keeps one.
     * @param {{ url: string, title: string }} options
     */
    async add({ url, title }) {
      const favorites = /** @type {Favorite[]} */ (await getAllItems());
      if (favorites.some((favorite) => favorite.url === url)) return;
      await saveItem({ url, title: title || url });
    },

    /** @param {{ id: string }} options */
    remove: ({ id }) => deleteItem(id),
  },
};

export default dataMod;
