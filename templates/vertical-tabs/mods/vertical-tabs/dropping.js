// Works out what dropping something means, without changing or drawing anything.

/** Places that aren't an item: where the first pin goes, and below everything. */
export const PIN_ZONE = "pin-zone";
export const END = "end";

/**
 * @typedef {{ id: string, part: "before" | "after" | "inside" }} Target
 * @typedef {{ type: "tab" | "folder", id: string, folder?: string | null, pinned?: boolean }} Item
 */

/** Whether a tab that is dropped there becomes a pin. @param {Item[]} items @param {Target | null} target */
export function isAmongPins(items, target) {
  return target?.id === PIN_ZONE || items.some(({ id, pinned }) => id === target?.id && pinned === true);
}

/**
 * What to ask of `tab-organizer`. `pin` is `null` if that stays as it is.
 * @param {Item[]} items Every tab and folder, in order.
 * @param {string | null} heldId
 * @param {Target | null} target
 * @returns {{ pin: boolean | null, after: string | null, folder: string | null } | null}
 */
export function planDrop(items, heldId, target) {
  const held = items.find(({ id }) => id === heldId);
  if (!held || !target || target.id === heldId) return null;
  const isPinned = held.pinned === true;
  const rest = items.filter(({ id }) => id !== heldId);
  if (isAmongPins(items, target)) {
    if (held.type === "folder") return null;
    const pins = rest.filter(({ pinned }) => pinned);
    return { pin: isPinned ? null : true, after: findPlace(pins, target), folder: null };
  }
  const outside = rest.filter((item) => !item.pinned && !item.folder);
  const pin = isPinned ? false : null;
  if (target.id === END) return { pin, after: outside[outside.length - 1]?.id ?? null, folder: null };
  const neighbour = rest.find(({ id }) => id === target.id);
  if (!neighbour) return null;
  // A tab that goes in a folder stops being a pin by itself.
  if (target.part === "inside") return { pin: null, after: null, folder: neighbour.id };
  if (neighbour.folder && held.type === "tab") {
    const inside = rest.filter(({ folder }) => folder === neighbour.folder);
    return { pin: null, after: findPlace(inside, target), folder: neighbour.folder };
  }
  // A folder can't go in another, so it goes beside that one. Not beside itself.
  if (neighbour.folder === heldId) return null;
  return { pin, after: findPlace(outside, { ...target, id: neighbour.folder || neighbour.id }), folder: null };
}

/** The item that it comes straight after, or `null` if it comes first. */
function findPlace(siblings, { id, part }) {
  const index = siblings.findIndex((item) => item.id === id);
  if (part === "after") return siblings[index]?.id ?? null;
  return siblings[index - 1]?.id ?? null;
}
