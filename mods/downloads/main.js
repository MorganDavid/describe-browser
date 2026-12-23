// Decides where a file goes, remembers downloads that ended, and opens `downloads-list`, which
// shows them, when one starts.
// To send some files elsewhere, write a data mod with `download.onStartDecision`: it is asked
// before this one.

import { runAction } from "core/actions";
import { deleteItem, getAllItems, saveItem } from "core/data";

/** The browser gives a data mod at most 10,000 items at once. */
const MOST_DOWNLOADS = 1_000;

/**
 * @typedef {object} EndedDownload
 * @property {string} id Of the item in the list.
 * @property {string} fileName
 * @property {string} file The full path. It may have gone since.
 * @property {string} url
 * @property {number | null} bytes
 * @property {number} startedAt
 * @property {number} endedAt
 * @property {"finished" | "failed"} state
 * @property {string} problem Why it failed, or nothing.
 */

/** @satisfies {import("core/data").DataMod} */
const dataMod = {
  decisions: {
    "download.onStartDecision": () => ({ where: "ask" }),
  },

  events: {
    /** Once for each, so the list stays closed if you close it. */
    "download.onStart": async () => {
      await runAction("downloads-list.openFloatingPanel");
    },
    "download.onFinish": ({ download }) => remember(download, "finished", ""),
    "download.onFail": ({ download, problem }) => remember(download, "failed", problem),
  },

  queries: {
    /** The last one first. */
    endedDownloads: async () => (await readDownloads()).reverse(),
  },

  actions: {
    /** Only from the list. The file stays.
     * @param {{ id: string }} options
     */
    removeFromList: ({ id }) => deleteItem(id),
  },
};

export default dataMod;

/**
 * In the order they ended.
 * @returns {Promise<EndedDownload[]>}
 */
async function readDownloads() {
  return getAllItems();
}

/**
 * @param {import("core/downloads").Download} download
 * @param {"finished" | "failed"} state
 * @param {string} problem
 */
async function remember({ fileName, file, url, bytes, startedAt }, state, problem) {
  await saveItem({ fileName, file, url, bytes, startedAt, state, problem, endedAt: Date.now() });
  const downloads = await readDownloads();
  await deleteItem(downloads.slice(0, -MOST_DOWNLOADS).map(({ id }) => id));
}
