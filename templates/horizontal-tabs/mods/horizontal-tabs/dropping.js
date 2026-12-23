// Works out what dropping something means, without changing or drawing anything.

/** A place that isn't an item: behind everything. */
export const END = "end";

/**
 * @typedef {{ id: string, part: "before" | "after" | "inside" }} Target
 * @typedef {{ type: "tab" | "folder", id: string, folder?: string | null, pinned?: boolean }} Item
 */

/**
 * What to ask of `tab-organizer`. Nothing can be pinned here, but a tab may be pinned in another config.
 * `tab-organizer` keeps those first, so they can only change places with each other, and nothing else can
 * go before them. One that you drag behind another tab, or in a folder, isn't pinned any more.
 * @param {Item[]} items Every tab and folder, in order.
 * @param {string | null} heldId
 * @param {Target | null} target
 * @returns {{ unpin: boolean, after: string | null, folder: string | null } | null} `null` if nothing
 *   can go there.
 */
export function planDrop(items, heldId, target) {
  const held = items.find(({ id }) => id === heldId);
  if (!held || !target || target.id === heldId) return null;
  const isPinned = held.pinned === true;
  const rest = items.filter(({ id }) => id !== heldId);
  const outside = rest.filter((item) => !item.pinned && !item.folder);
  if (target.id === END) return { unpin: isPinned, after: outside[outside.length - 1]?.id ?? null, folder: null };
  const neighbour = rest.find(({ id }) => id === target.id);
  if (!neighbour) return null;
  if (neighbour.pinned) {
    const pinned = rest.filter((item) => item.pinned);
    if (isPinned) return { unpin: false, after: findPlace(pinned, target), folder: null };
    const isBehindThem = target.part === "after" && neighbour === pinned[pinned.length - 1];
    return isBehindThem ? { unpin: false, after: null, folder: null } : null;
  }
  // `tab-organizer` unpins a tab that goes in a folder by itself.
  if (target.part === "inside") return { unpin: false, after: null, folder: neighbour.id };
  if (neighbour.folder && held.type === "tab") {
    const inside = rest.filter(({ folder }) => folder === neighbour.folder);
    return { unpin: false, after: findPlace(inside, target), folder: neighbour.folder };
  }
  // A folder can't go in another, so it goes beside that one. Not beside itself.
  if (neighbour.folder === heldId) return null;
  const place = findPlace(outside, { ...target, id: neighbour.folder || neighbour.id });
  return { unpin: isPinned, after: place, folder: null };
}

/** The item that it comes straight after, or `null` if it comes first. */
function findPlace(siblings, { id, part }) {
  const index = siblings.findIndex((item) => item.id === id);
  if (part === "after") return siblings[index]?.id ?? null;
  return siblings[index - 1]?.id ?? null;
}
