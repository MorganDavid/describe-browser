// Keeps the bookmarks. It never draws; `bookmarks-panel` shows them.
// They are only in memory, so they go when the browser quits.

import { newId } from "core/data";

/** @typedef {{ id: string, url: string, title: string }} Bookmark */

/** @type {Bookmark[]} */
const bookmarks = [];

/** @satisfies {import("core/data").DataMod} */
const dataMod = {
  queries: {
    list: () => bookmarks,
  },

  actions: {
    /** @param {{ url: string, title: string }} options */
    add({ url, title }) {
      const bookmark = { id: newId(), url, title };
      bookmarks.push(bookmark);
      return bookmark;
    },

    /** @param {{ id: string }} options */
    remove({ id }) {
      const index = bookmarks.findIndex((bookmark) => bookmark.id === id);
      if (index !== -1) bookmarks.splice(index, 1);
    },
  },
};

export default dataMod;
