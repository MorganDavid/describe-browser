// Keeps the open pull requests of one person, from GitHub. Without a password, so only
// those that everyone can see.

import { getAllItems, runActionLater, saveItem } from "core/data";

const MINUTES_BETWEEN_LOOKS = 5;

/**
 * @typedef {{ url: string, title: string, repository: string }} PullRequest
 * @typedef {{ id?: string, person: string, pullRequests: PullRequest[], checkedAt: number | null }} Saved
 */

/** @satisfies {import("core/data").DataMod} */
const dataMod = {
  queries: { read },

  actions: {
    /**
     * Whose pull requests to show.
     * @param {{ person: string }} options
     */
    async choosePerson({ person }) {
      const { id } = await read();
      await saveItem({ ...(id && { id }), person: person.trim(), pullRequests: [], checkedAt: null });
      await look();
    },
    look,
  },

  events: { "browser.onStart": look },
};

export default dataMod;

/** @returns {Promise<Saved>} */
async function read() {
  const nothing = { person: "", pullRequests: [], checkedAt: null };
  return { ...nothing, ...(await getAllItems())[0] };
}

async function look() {
  // First, so that a failure doesn't end it.
  runActionLater(MINUTES_BETWEEN_LOOKS * 60_000, "look");
  const saved = await read();
  if (saved.person === "") return;
  const search = encodeURIComponent(`is:pr is:open author:${saved.person}`);
  const response = await fetch(`https://api.github.com/search/issues?per_page=50&q=${search}`, {
    headers: { Accept: "application/vnd.github+json", "User-Agent": "browser-mod" },
  });
  if (!response.ok) throw new Error(`GitHub answered ${response.status}. Is the name right?`);
  const { items } = /** @type {{ items: any[] }} */ (await response.json());
  const pullRequests = items.map((item) => ({
    url: item.html_url,
    title: item.title,
    repository: item.repository_url.split("/").slice(-2).join("/"),
  }));
  await saveItem({ ...saved, pullRequests, checkedAt: Date.now() });
}
