// Keeps the bookmarks. It never draws; `bookmarks-panel` shows them.

import { deleteItem, getAllItems, saveItem } from "core/data";

/** @typedef {{ id: string, url: string, title: string }} Bookmark */

/** @satisfies {import("core/data").DataMod} */
const dataMod = {
  queries: {
    list: readBookmarks,
  },

  actions: {
    /** @param {{ url: string, title: string }} options */
    add: ({ url, title }) => saveItem({ url, title }),

    /** @param {{ id: string }} options */
    remove: ({ id }) => deleteItem(id),
  },
};

export default dataMod;

/**
 * Every query uses this, so that only this has to know about old bookmarks.
 * @returns {Promise<Bookmark[]>}
 */
async function readBookmarks() {
  const bookmarks = await getAllItems();
  // Those from before a field was added don't have it.
  return bookmarks.map((bookmark) => ({ title: bookmark.url, ...bookmark }));
}
