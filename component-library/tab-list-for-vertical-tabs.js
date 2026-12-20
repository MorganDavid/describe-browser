// How a vertical list of tabs reads and changes what `tab-organizer` remembers, as in Arc:
// - Favorites: tiles at the top. They keep their pinned page, and stay when their tab closes.
// - Pinned: rows and folders above a line. The same, also for the tabs in a pinned folder.
// - Normal: rows and folders below the line. A tab here is gone when it closes.
// A pin that has left its pinned page shows "icon / title". Clicking the icon goes back to it.
//
// The list itself draws the rows, tiles and folders where it likes. A horizontal list reads the
// same data in its own way, with `tab-list-for-horizontal-tabs.js`.

import { div } from "gpui-kit";
import { h_flex } from "gpui-base";
import { runAction } from "core/actions";
import { closeTab, getOpenTabs, openTab, reloadTab, showTab } from "core/tabs";
import { getTheme } from "core/theme";
import { IconButton, ListRow, SiteIcon } from "core/ui";

/** Targets of a drop that aren't an item. The first two are only there while their section is empty. */
export const PLACE_FOR_FIRST_FAVORITE = "place-for-first-favorite";
export const PLACE_FOR_FIRST_PINNED_TAB = "place-for-first-pinned-tab";
export const PLACE_AFTER_EVERYTHING = "place-after-everything";

/** A closed pin, or a tab whose page was unloaded to save memory. */
const OPACITY_OF_TAB_WITHOUT_PAGE = 0.55;

/**
 * @typedef {import("core/tabs").Tab} Tab
 * @typedef {"favorites" | "pinned" | "normal"} Section
 * @typedef {{ url: string, title: string }} PinnedPage
 * @typedef {object} TabRow A tab, or a closed pin.
 * @property {"tab"} type
 * @property {string} id
 * @property {string | null} folder
 * @property {Section} section
 * @property {PinnedPage | null} pinnedPage
 * @property {boolean} isOpen
 * @property {Tab | null} tab `null` for a closed pin.
 * @property {string} url Of its page, or of its pinned page if it is closed.
 * @property {string} title The same. Never empty.
 * @property {boolean} hasLeftPinnedPage Draw it as "icon / title".
 * @typedef {{ type: "folder", id: string, name: string, section: "pinned" | "normal" }} FolderRow
 * @typedef {TabRow | FolderRow} Row
 * @typedef {{ favorites: TabRow[], pinned: Row[], normal: Row[], all: Row[] }} Sections
 * @typedef {{ id: string, part: "before" | "after" | "inside" }} Target
 * @typedef {{ label: string, icon: string, onChoose: (cx: any) => void }} Choice
 * @typedef {(cx: any, act: () => Promise<unknown> | unknown) => void} Change Runs an action, and
 *   shows why if it fails. Each list has its own.
 */

/**
 * Puts the items of `readFromDataMod("tab-organizer", "items")` with the open tabs. Before that
 * has a result, every open tab is a normal row. A tab that just opened or closed may not be in
 * both yet.
 * @param {readonly any[] | null} items
 * @param {{ leaveOut?: (tab: Tab) => boolean }} [options] Tabs that the list doesn't show, such
 *   as a glance: `(tab) => tab.label === "glance"`.
 * @returns {Sections}
 */
export function arrangeTabsForVerticalTabs(items, { leaveOut = () => false } = {}) {
  const openTabs = new Map(getOpenTabs().map((tab) => [tab.id, tab]));
  /** @type {Row[]} */
  const all = [];
  for (const item of items ?? []) {
    if (item.type === "folder") {
      all.push({ type: "folder", id: item.id, name: item.name, section: item.section ?? "normal" });
      continue;
    }
    const tab = openTabs.get(item.id) ?? null;
    openTabs.delete(item.id);
    // A tab that has just closed is no closed pin yet.
    const isLeftOut = tab ? leaveOut(tab) : item.isOpen !== false;
    if (isLeftOut) continue;
    all.push(makeTabRow(item, tab));
  }
  for (const tab of openTabs.values()) {
    if (leaveOut(tab)) continue;
    all.push(makeTabRow({ id: tab.id, folder: null, section: "normal", pinnedPage: null }, tab));
  }
  return {
    favorites: /** @type {TabRow[]} */ (all.filter((row) => row.section === "favorites")),
    pinned: all.filter((row) => row.section === "pinned"),
    normal: all.filter((row) => row.section === "normal"),
    all,
  };
}

/** @returns {TabRow} */
function makeTabRow(item, tab) {
  const pinnedPage = item.section === "normal" ? null : item.pinnedPage ?? null;
  const url = tab?.url ?? pinnedPage?.url ?? "";
  const title = tab ? tab.title || tab.url : pinnedPage?.title || url;
  return {
    type: "tab", id: item.id, folder: item.folder ?? null, section: item.section, pinnedPage,
    isOpen: tab !== null, tab, url, title: title || "New tab",
    hasLeftPinnedPage: tab !== null && pinnedPage !== null && !isSamePage(tab.url, pinnedPage.url),
  };
}

/** The same page, also with another #part or a / at the end. */
function isSamePage(one, other) {
  const plain = (url) => url.replace(/#.*$/, "").replace(/\/$/, "");
  return plain(one) === plain(other);
}

/** Shows the tab, or opens a closed pin at its pinned page. @param {TabRow} row @param {Change} change */
export function showTabInVerticalTabs(row, change, cx) {
  if (row.isOpen) return showTab(row.id);
  change(cx, () => runAction("tab-organizer.showPin", { id: row.id }));
}

/**
 * Closes the tab. A pin stays in the list, closed, and opens at its pinned page next time. A closed
 * pin is removed.
 * @param {TabRow} row @param {Change} change
 */
export function closeTabInVerticalTabs(row, change, cx) {
  if (row.isOpen) return closeTab(row.id);
  change(cx, () => runAction("tab-organizer.forgetTab", { id: row.id }));
}

/**
 * A row for a tab or a closed pin, with its own button to close it. Dimmed if it has no page.
 * @param {TabRow} row
 * @param {{ isShown: boolean, change: Change }} options
 */
export function renderTabRowForVerticalTabs(row, { isShown, change }) {
  const { id } = row;
  const listRow = ListRow.new(id).start(renderStartOfTabRow(row, change)).label(row.title)
    .selected(isShown)
    .end_on_hover(renderCloseButton(row, change))
    .on_click((event, cx) => showTabInVerticalTabs(row, change, cx));
  const hasNoPage = !row.isOpen || row.tab?.live === "unloaded";
  return hasNoPage ? div().opacity(OPACITY_OF_TAB_WITHOUT_PAGE).child(listRow) : listRow;
}

/** The icon, or "icon /" with an icon that goes back to the pinned page. */
function renderStartOfTabRow(row, change) {
  if (!row.hasLeftPinnedPage) return SiteIcon.new(row.url);
  const theme = getTheme();
  // Pulled left by its padding, so that the icon is where those of other rows are.
  return h_flex().flex_none().items_center().gap(3).ml(-3)
    // No background of its own, also on the selected row. Only under the mouse, so that it shows
    // that it can be clicked.
    .child(div().id(`back-to-pinned-page-${row.id}`).flex_none().p(3).rounded(5).cursor_pointer()
      .hover((icon) => icon.bg(theme.border))
      .tooltip("Back to Pinned URL")
      .on_click((event, cx) => {
        // Not a click on the row as well.
        cx.stop_propagation();
        change(cx, () => runAction("tab-organizer.goBackToPinnedPage", { id: row.id }));
      })
      .child(SiteIcon.new(row.pinnedPage.url)))
    .child(div().flex_none().text_color(theme.muted_foreground).child("/"))
    .child(SiteIcon.new(row.url));
}

/** "−" keeps a pin, and "×" closes a tab or removes a closed pin. */
function renderCloseButton(row, change) {
  const isOpenPin = row.isOpen && row.section !== "normal";
  const tooltip = !row.isOpen ? "Remove" : isOpenPin ? "Close, and keep it pinned" : "Close";
  return IconButton.new(`close-${row.id}`, isOpenPin ? "minus" : "x").small().tooltip(tooltip)
    .on_click((event, cx) => closeTabInVerticalTabs(row, change, cx));
}

/**
 * The choices of a tab's right-click menu. Moving and the pinned page need `tab-organizer`, so they
 * are only there with `canArrange`.
 * @param {TabRow} row
 * @param {{ all: Row[], canArrange: boolean, change: Change }} options
 * @returns {Choice[]}
 */
export function listChoicesForTabInVerticalTabs(row, { all, canArrange, change }) {
  const { id } = row;
  /** @param {() => Promise<unknown>} run */
  const act = (run) => (cx) => change(cx, run);
  /** @type {Choice[]} */
  const choices = [];
  if (row.isOpen) {
    choices.push({ label: "Reload", icon: "rotate-cw", onChoose: () => reloadTab(id) });
    choices.push({ label: "Duplicate", icon: "copy", onChoose: () => openTab(row.url, { openerId: id }) });
  }
  if (canArrange && row.hasLeftPinnedPage) {
    choices.push({ label: "Back to Pinned URL", icon: "undo-2", onChoose: act(() => runAction("tab-organizer.goBackToPinnedPage", { id })) });
    choices.push({
      label: "Replace Pinned URL with Current", icon: "map-pin",
      onChoose: act(() => runAction("tab-organizer.replacePinnedPageWithCurrent", { id })),
    });
  }
  if (canArrange) {
    if (row.section !== "favorites") {
      choices.push({ label: "Move to Favorites", icon: "star", onChoose: act(() => runAction("tab-organizer.setSection", { id, section: "favorites" })) });
    }
    if (row.section !== "pinned" || row.folder !== null) {
      choices.push({ label: "Move to Pinned", icon: "pin", onChoose: act(() => runAction("tab-organizer.setSection", { id, section: "pinned" })) });
    }
    if (row.section !== "normal") {
      choices.push({ label: "Unpin", icon: "pin-off", onChoose: act(() => runAction("tab-organizer.setSection", { id, section: "normal" })) });
    }
  }
  if (row.isOpen) {
    choices.push({ label: "Close", icon: "x", onChoose: () => closeTab(id) });
  } else {
    choices.push({ label: "Remove", icon: "x", onChoose: act(() => runAction("tab-organizer.forgetTab", { id })) });
  }
  const others = all.filter((other) => other.type === "tab" && other.id !== id && other.section === "normal");
  if (others.length > 0) {
    choices.push({
      label: "Close others, keep pins", icon: "copy-x",
      onChoose: () => others.forEach((other) => closeTab(other.id)),
    });
  }
  return choices;
}

/**
 * The choices of a folder's right-click menu, besides renaming it, which the list does itself.
 * @param {FolderRow} folder
 * @param {{ change: Change }} options
 * @returns {Choice[]}
 */
export function listChoicesForFolderInVerticalTabs({ id, section }, { change }) {
  /** @param {() => Promise<unknown>} run */
  const act = (run) => (cx) => change(cx, run);
  return [
    section === "pinned"
      ? { label: "Unpin, with its tabs", icon: "pin-off", onChoose: act(() => runAction("tab-organizer.setSection", { id, section: "normal" })) }
      : { label: "Move to Pinned, with its tabs", icon: "pin", onChoose: act(() => runAction("tab-organizer.setSection", { id, section: "pinned" })) },
    { label: "Remove, but keep its tabs", icon: "x", onChoose: act(() => runAction("tab-organizer.removeFolder", { id })) },
  ];
}

/**
 * Makes a folder, in Pinned, as in Arc. Returns its ID.
 * @param {string} name
 */
export function createFolderInVerticalTabs(name) {
  return runAction("tab-organizer.createFolder", { name, section: "pinned" });
}

/**
 * Whether a tab that is dropped there becomes a favorite, so it can be drawn like one while held.
 * @param {Row[]} all
 * @param {Target | null} target
 */
export function isAmongFavorites(all, target) {
  if (target?.id === PLACE_FOR_FIRST_FAVORITE) return true;
  return all.some(({ id, section }) => id === target?.id && section === "favorites");
}

/**
 * What a drop means, without changing anything: what to give `tab-organizer.move`, or `null` if
 * nothing can go there. A tab that goes in a folder gets its section. Folders are never favorites,
 * and never go in another folder.
 * @param {Row[]} all Every row, also those in closed folders, in order.
 * @param {string | null} heldId
 * @param {Target | null} target
 * @returns {{ id: string, after: string | null, folder: string | null, section: Section | null } | null}
 */
export function planDropInVerticalTabs(all, heldId, target) {
  const held = all.find(({ id }) => id === heldId);
  if (!held || !target || target.id === heldId) return null;
  const isFolder = held.type === "folder";
  // A folder takes its tabs along, so nothing goes beside them.
  const rest = all.filter((row) => row.id !== heldId && !(row.type === "tab" && row.folder === heldId));
  const plan = (after, folder, section) => ({ id: heldId, after, folder, section });
  const topLevel = (section) => rest.filter((row) => row.section === section && !(row.type === "tab" && row.folder));
  if (target.id === PLACE_FOR_FIRST_FAVORITE) return isFolder ? null : plan(null, null, "favorites");
  if (target.id === PLACE_FOR_FIRST_PINNED_TAB) return plan(null, null, "pinned");
  if (target.id === PLACE_AFTER_EVERYTHING) {
    const normal = topLevel("normal");
    return plan(normal[normal.length - 1]?.id ?? null, null, "normal");
  }
  const neighbour = rest.find(({ id }) => id === target.id);
  if (!neighbour) return null;
  if (neighbour.section === "favorites") {
    return isFolder ? null : plan(findPlace(topLevel("favorites"), target), null, "favorites");
  }
  if (target.part === "inside") {
    return neighbour.type === "folder" && !isFolder ? plan(null, neighbour.id, null) : null;
  }
  const folderOfNeighbour = neighbour.type === "tab" ? neighbour.folder : null;
  if (folderOfNeighbour && !isFolder) {
    const inside = rest.filter((row) => row.type === "tab" && row.folder === folderOfNeighbour);
    return plan(findPlace(inside, target), folderOfNeighbour, null);
  }
  // A folder goes beside the folder of the tab that it is dropped on.
  const besides = { ...target, id: folderOfNeighbour ?? neighbour.id };
  return plan(findPlace(topLevel(neighbour.section), besides), null, neighbour.section);
}

/** The row that it comes straight after, or `null` if it comes first. */
function findPlace(siblings, { id, part }) {
  const index = siblings.findIndex((row) => row.id === id);
  if (part === "after") return siblings[index]?.id ?? null;
  return siblings[index - 1]?.id ?? null;
}
