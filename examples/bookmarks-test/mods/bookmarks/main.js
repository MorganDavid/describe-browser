// Keeps the bookmarks. It never draws; `bookmarks-panel` shows them.
// They are only in memory, so they go when the browser quits.

import { newId } from "core/data";

const bookmarks = [];

export default {
  queries: {
    list: () => bookmarks,
  },

  actions: {
    add({ url, title }) {
      const bookmark = { id: newId(), url, title };
      bookmarks.push(bookmark);
      return bookmark;
    },

    remove({ id }) {
      const index = bookmarks.findIndex((bookmark) => bookmark.id === id);
      if (index !== -1) bookmarks.splice(index, 1);
    },
  },
};
