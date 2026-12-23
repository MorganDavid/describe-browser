// How a row of tabs reads and changes what `tab-organizer` remembers. A row has little room, so it
// has no pinned pages and no line between sections:
// - Favorites and pinned tabs are both "pinned". They come first, and look like any other tab.
// - A pin whose tab was closed isn't in the row. It is still there in a vertical list, such as in
//   another config, which reads the same data with `tab-list-for-vertical-tabs.js`.
// - Dragging never pins a tab. Dragging a pinned one behind the others unpins it.

import { runAction } from "core/actions";
import { getOpenTabs } from "core/tabs";

/** The target of a drop behind everything. */
export const PLACE_AFTER_EVERYTHING = "end";

/**
 * @typedef {{ type: "tab", id: string, folder: string | null, pinned: boolean, url: string, title: string, live: "none" | "loading" | "ready" | "unloaded", certificate: import("core/tabs").Certificate | null }} TabItem
 *   An open tab. `title` is the name that the tab was given in a vertical list, or else the title
 *   of its page, or its address. `live` is as `Tab.live`, and `certificate` as `Tab.certificate`, or `null`.
 * @typedef {{ type: "folder", id: string, name: string, pinned: boolean }} FolderItem
 * @typedef {TabItem | FolderItem} Item
 * @typedef {{ id: string, part: "before" | "after" | "inside" }} Target
 * @typedef {{ type: "tab" | "folder", id: string, folder?: string | null, pinned: boolean }} DraggedItem
 *   All that a drop needs of an item.
 */

/**
 * Reshapes the items of `readFromDataMod("tab-organizer", "items")` for a row. It never reads the
 * open tabs: `tab-organizer` already put those in, at the same moment, so the row never shows a
 * tab as both open and closed. Without `tab-organizer` (`items` is `null`), every open tab is
 * there, unpinned, but for those with `isLeftOutOfTabLists`, as `tab-organizer` does.
 * @param {readonly any[] | null} items
 * @returns {Item[]}
 */
export function arrangeTabsForHorizontalTabs(items) {
  if (!items) {
    // Only for a row without `tab-organizer`: the one place where it reads the open tabs.
    return getOpenTabs().filter((tab) => !tab.isLeftOutOfTabLists).map((tab) => ({
      type: "tab", id: tab.id, folder: null, pinned: false, url: tab.url, title: tab.title || tab.url,
      live: tab.live,
      certificate: tab.certificate ?? null,
    }));
  }
  /** @type {Item[]} */
  const arranged = [];
  for (const item of items) {
    const pinned = item.section !== undefined && item.section !== "normal";
    if (item.type === "folder") {
      arranged.push({ type: "folder", id: item.id, name: item.name, pinned });
    } else if (item.isOpen !== false) {
      arranged.push({
        type: "tab", id: item.id, folder: item.folder ?? null, pinned, url: item.url ?? "",
        title: item.title || item.url || "", live: item.live ?? "ready", certificate: item.certificate ?? null,
      });
    }
  }
  return arranged;
}

/**
 * Pins a tab as a favorite, or unpins it.
 * @param {string} id
 * @param {boolean} on
 */
export function setFavoriteInHorizontalTabs(id, on) {
  return runAction("tab-organizer.setSection", { id, section: on ? "favorites" : "normal" });
}

/**
 * Does what `planDropInHorizontalTabs` planned.
 * @param {NonNullable<ReturnType<typeof planDropInHorizontalTabs>>} plan
 */
export function moveInHorizontalTabs(plan) {
  return runAction("tab-organizer.move", plan);
}

/**
 * What a drop means, without changing anything: what to give `tab-organizer.move`, or `null` if
 * nothing can go there. Pinned ones stay first, so they only change places with each other, and
 * nothing else can go before them. One that you drag behind the others, or in a normal folder,
 * isn't pinned any more.
 * @param {DraggedItem[]} items Every tab and folder, in order.
 * @param {string | null} heldId
 * @param {Target | null} target
 * @returns {{ id: string, after: string | null, folder: string | null, section: "normal" | null } | null}
 */
export function planDropInHorizontalTabs(items, heldId, target) {
  const held = items.find(({ id }) => id === heldId);
  if (!held || !target || target.id === heldId) return null;
  const unpin = held.pinned ? "normal" : null;
  const plan = (after, folder, section) => ({ id: heldId, after, folder, section });
  const rest = items.filter(({ id }) => id !== heldId);
  const outside = rest.filter((item) => !item.pinned && !(item.type === "tab" && item.folder));
  if (target.id === PLACE_AFTER_EVERYTHING) return plan(outside[outside.length - 1]?.id ?? null, null, unpin);
  const neighbour = rest.find(({ id }) => id === target.id);
  if (!neighbour) return null;
  if (neighbour.pinned) {
    const pinned = rest.filter((item) => item.pinned && !(item.type === "tab" && item.folder));
    const besides = { ...target, id: (neighbour.type === "tab" && neighbour.folder) || neighbour.id };
    if (held.pinned) return plan(findPlace(pinned, besides), null, null);
    const isBehindThem = target.part === "after" && besides.id === pinned[pinned.length - 1]?.id;
    return isBehindThem ? plan(null, null, "normal") : null;
  }
  // A tab that goes in a folder gets that folder's section.
  if (target.part === "inside") return neighbour.type === "folder" ? plan(null, neighbour.id, null) : null;
  const folderOfNeighbour = neighbour.type === "tab" ? neighbour.folder : null;
  if (folderOfNeighbour && held.type === "tab") {
    const inside = rest.filter((item) => item.type === "tab" && item.folder === folderOfNeighbour);
    return plan(findPlace(inside, target), folderOfNeighbour, null);
  }
  // A folder can't go in another, so it goes beside that one. Not beside itself.
  if (folderOfNeighbour === heldId) return null;
  return plan(findPlace(outside, { ...target, id: folderOfNeighbour || neighbour.id }), null, unpin);
}

/** The item that it comes straight after, or `null` if it comes first. */
function findPlace(siblings, { id, part }) {
  const index = siblings.findIndex((item) => item.id === id);
  if (part === "after") return siblings[index]?.id ?? null;
  return siblings[index - 1]?.id ?? null;
}
