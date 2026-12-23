// How a vertical list of tabs reads and changes what `tab-organizer` remembers, as in Arc:
// - Favorites: tiles at the top. They keep their pinned page, and stay when their tab closes.
// - Pinned: rows and folders above a line. The same, also for the tabs in a pinned folder.
// - Normal: rows and folders below the line. A tab here is gone when it closes.
// A pin that has left its pinned page shows "icon / title". Clicking the icon goes back to it.
//
// The list itself draws the rows, tiles and folders where it likes. A horizontal list reads the
// same data in its own way, with `tab-list-for-horizontal-tabs.js`.

import { div, svg } from "gpui-kit";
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
 * @property {string | null} name The one it was given, which `title` is then. `null` if it has none.
 * @property {string} title Its name, or the title of its page, or of its pinned page if it is
 *   closed. Never empty.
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
 * has a result, every open tab is a normal row. A tab that was given a name has it as its title. A tab that just opened or closed may not be in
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
    // A normal tab that has just closed goes at once. A pin stays: it is a closed pin from now
    // on, also before tab-organizer has noticed, so that its row doesn't flash.
    const hasJustClosed = item.isOpen !== false;
    const isLeftOut = tab ? leaveOut(tab) : hasJustClosed && (item.section ?? "normal") === "normal";
    if (isLeftOut) continue;
    all.push(makeTabRow(item, tab));
  }
  // Without tab-organizer, every open tab is a normal one. With it, a tab it hasn't placed yet
  // waits for it: it may be a pin that is opening again, which mustn't look normal for a moment.
  for (const tab of items ? [] : openTabs.values()) {
    if (leaveOut(tab)) continue;
    all.push(makeTabRow({ id: tab.id, folder: null, section: "normal", pinnedPage: null, name: null }, tab));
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
  const name = item.name || null;
  const title = name ?? (tab ? tab.title || tab.url : pinnedPage?.title || url);
  return {
    type: "tab", id: item.id, folder: item.folder ?? null, section: item.section, pinnedPage,
    isOpen: tab !== null, tab, url, name, title: title || "New tab",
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
 * A row for a tab or a closed pin. Dimmed if it has no page. A pin looks as in Arc, and others are
 * a `ListRow`, with their own button to close them.
 * @param {TabRow} row
 * @param {{ isShown: boolean, change: Change }} options
 */
export function renderTabRowForVerticalTabs(row, { isShown, change }) {
  const content = row.section === "normal"
    ? renderNormalTabRowForVerticalTabs(row, { isShown, change })
    : renderPinnedTabRowForVerticalTabs(row, { isShown, change });
  const hasNoPage = !row.isOpen || row.tab?.live === "unloaded";
  return hasNoPage ? div().opacity(OPACITY_OF_TAB_WITHOUT_PAGE).child(content) : content;
}

function renderNormalTabRowForVerticalTabs(row, { isShown, change }) {
  return ListRow.new(row.id).start(SiteIcon.new(row.url)).label(row.title)
    .selected(isShown)
    .end_on_hover(IconButton.new(`close-${row.id}`, "x").small().tooltip("Close")
      .on_click((event, cx) => closeTabInVerticalTabs(row, change, cx)))
    .on_click((event, cx) => showTabInVerticalTabs(row, change, cx));
}

// How a pinned row looks, measured in a recording of Arc.
const HEIGHT_OF_PINNED_ROW = 36;
const CORNERS_OF_PINNED_ROW = 10;
const SPACE_BEFORE_ICON = 10;
/** The part at the left that goes back to the pinned page. It darkens under the mouse. */
const WIDTH_OF_PART_THAT_GOES_BACK = 35;
const SPACE_AFTER_ICON_AND_BEFORE_SLASH = 2;
const SPACE_AFTER_SLASH = 4;
/** Under the mouse, the title moves up, to make room for "Back to Pinned URL" below it. */
const HOW_FAR_TITLE_MOVES_UP = 7;
const SIZE_OF_CLOSE_BUTTON = 24;
const MILLISECONDS_OF_FADING_IN = 100;
/** The name of the group of a pinned row, so that its "−" shows only under the mouse. */
const GROUP_OF_PINNED_ROW = "pinned-tab-row";

/**
 * Which pinned row has the mouse over its part that goes back, or over its button to close it.
 * Only one at a time can. `on_hover` sets them, and the list draws again.
 */
const partsUnderMouse = { rowWithPartThatGoesBack: null };

/**
 * Sets one of `partsUnderMouse`, and draws again if it changed.
 * @param {"rowWithPartThatGoesBack"} part
 */
function rememberWhetherPartIsUnderMouse(part, id, isUnderMouse, cx) {
  const before = partsUnderMouse[part];
  if (isUnderMouse) partsUnderMouse[part] = id;
  else if (before === id) partsUnderMouse[part] = null;
  if (partsUnderMouse[part] !== before) cx.notify();
}

/** A colour between two others: `amount` 0 is `under`, 1 is `color`. */
function mixColors(color, under, amount) {
  const read = (hex, at) => parseInt(hex.slice(at, at + 2), 16);
  const channel = (at) => Math.round(read(color, at) * amount + read(under, at) * (1 - amount))
    .toString(16).padStart(2, "0");
  return /** @type {`#${string}`} */ (`#${channel(1)}${channel(3)}${channel(5)}`);
}

/**
 * Something that can be clicked inside a row. It stops the press as well as the click, so that the
 * row neither shows its tab nor starts to be dragged. Only stopping the click would also hide the
 * release from the list, which then still thinks the row is held, and drags it at the next move of
 * the mouse. `content` is inside, so that it hears of the press and the click first.
 */
function renderWithoutPressOnRow(id, content) {
  const keepToItself = (event, cx) => cx.stop_propagation();
  return div().id(id).flex_none().on_mouse_down("left", keepToItself).on_click(keepToItself)
    .child(content);
}

/**
 * As in Arc: "icon / title" once it has left its pinned page. The mouse over the icon darkens the
 * left of the row, hides the "/", and shows "Back to Pinned URL" below the title. A click there
 * goes back. "−" shows only under the mouse, and closes the tab but keeps the pin.
 */
function renderPinnedTabRowForVerticalTabs(row, { isShown, change }) {
  const theme = getTheme();
  // Nothing tells it when the part goes away, after a click on it took the row back.
  if (!row.hasLeftPinnedPage && partsUnderMouse.rowWithPartThatGoesBack === row.id) {
    partsUnderMouse.rowWithPartThatGoesBack = null;
  }
  const isPartThatGoesBackUnderMouse = partsUnderMouse.rowWithPartThatGoesBack === row.id;
  // The part that goes back is only under the mouse while the row is too, which then has `accent`.
  const colorOfRow = isShown ? theme.background : theme.accent;
  return h_flex().id(row.id).group(GROUP_OF_PINNED_ROW).relative().flex_none().w_full()
    .h(HEIGHT_OF_PINNED_ROW).rounded(CORNERS_OF_PINNED_ROW).pr(6).items_center()
    .when(isShown, (pin) => pin.bg(theme.background)
      .shadow([{ y: 1, blur: 3, color: "#0000001f" }]))
    .when(!isShown, (pin) => pin.hover((style) => style.bg(theme.accent)))
    .on_click((event, cx) => showTabInVerticalTabs(row, change, cx))
    .child(row.hasLeftPinnedPage
      ? renderPartThatGoesBackToPinnedPage(row, change, isPartThatGoesBackUnderMouse, colorOfRow)
      : div().flex_none().pl(SPACE_BEFORE_ICON).pr(10).child(SiteIcon.new(row.url)))
    .child(renderTitleOfPinnedTabRow(row, isPartThatGoesBackUnderMouse))
    // A closed pin has no button: it is removed from its right-click menu, or by dragging it out.
    .when(row.isOpen, (pinnedRow) =>
      pinnedRow.child(renderCloseButtonOfPinnedTabRow(row, change, isPartThatGoesBackUnderMouse, colorOfRow)));
}

/** "icon /" at the left of the row, whose whole height can be clicked. */
function renderPartThatGoesBackToPinnedPage(row, change, isUnderMouse, colorOfRow) {
  const theme = getTheme();
  const part = h_flex().id(`back-to-pinned-page-${row.id}`).w(WIDTH_OF_PART_THAT_GOES_BACK)
    .h(HEIGHT_OF_PINNED_ROW).pl(SPACE_BEFORE_ICON).items_center().rounded_l(CORNERS_OF_PINNED_ROW)
    .when(isUnderMouse, (part) => part.bg(mixColors(theme.foreground, colorOfRow, 0.05)))
    .on_hover((isHovered, cx) =>
      rememberWhetherPartIsUnderMouse("rowWithPartThatGoesBack", row.id, isHovered, cx))
    .on_click((event, cx) => {
      partsUnderMouse.rowWithPartThatGoesBack = null;
      change(cx, () => runAction("tab-organizer.goBackToPinnedPage", { id: row.id }));
    })
    .child(SiteIcon.new(row.url))
    // Large and thin, so that it is as high as the icon.
    .child(div().flex_none().ml(SPACE_AFTER_ICON_AND_BEFORE_SLASH).text_size(19).font_weight(300)
      .text_color(mixColors(theme.muted_foreground, colorOfRow, 0.5))
      .opacity(isUnderMouse ? 0 : 1)
      .child("/"));
  return renderWithoutPressOnRow(`place-of-back-to-pinned-page-${row.id}`, part).mr(SPACE_AFTER_SLASH);
}

/** The title, and "Back to Pinned URL" below it, which fades in while it can be clicked. */
function renderTitleOfPinnedTabRow(row, isPartThatGoesBackUnderMouse) {
  const isMovedUp = isPartThatGoesBackUnderMouse;
  /** @type {import("gpui-shell").TransitionPolicy} */
  const fadingIn = { duration: MILLISECONDS_OF_FADING_IN, easing: "ease-out" };
  const title = div().id(`title-of-${row.id}`).relative().top(isMovedUp ? -HOW_FAR_TITLE_MOVES_UP : 0)
    // It moves only on the way there. Back, it jumps, as in Arc.
    .when(isMovedUp, (title) => title.transition("top", fadingIn))
    .child(div().truncate().child(row.title))
    .when(row.hasLeftPinnedPage, (title) => title.child(
      div().id(`back-to-pinned-page-label-${row.id}`).absolute().top("100%").left(0).right(0)
        .truncate().text_size(11).text_color(getTheme().muted_foreground)
        .opacity(isMovedUp ? 1 : 0)
        .when(isMovedUp, (label) => label.transition("opacity", fadingIn))
        .child("Back to Pinned URL")));
  return div().id(`place-of-title-of-${row.id}`).flex_1().min_w_0().h_full().flex().flex_col()
    .justify_center()
    .child(title);
}

/**
 * "−" closes the tab and keeps the pin. Only under the mouse, also
 * on the row on screen, and not while the mouse is over the part that goes back.
 */
function renderCloseButtonOfPinnedTabRow(row, change, isPartThatGoesBackUnderMouse, colorOfRow) {
  const theme = getTheme();
  const mark = div().w(14).h(2).rounded(1).bg(theme.muted_foreground);
  // Its square is only a style under the mouse. Nothing is drawn again for it, so nothing flashes.
  const button = h_flex().id(`close-${row.id}`).size(SIZE_OF_CLOSE_BUTTON).rounded(6)
    .items_center().justify_center()
    .hover((square) => square.bg(mixColors(theme.foreground, colorOfRow, 0.07)))
    .tooltip("Close, and keep it pinned")
    .on_click((event, cx) => closeTabInVerticalTabs(row, change, cx))
    .child(mark);
  return renderWithoutPressOnRow(`place-of-close-${row.id}`, button)
    .opacity(0)
    .when(!isPartThatGoesBackUnderMouse, (place) =>
      place.group_hover(GROUP_OF_PINNED_ROW, (style) => style.opacity(1)));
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
  // A tab in a folder goes where its folder is, so it has no choices of its own for that.
  if (canArrange && row.folder === null) {
    if (row.section !== "favorites") {
      choices.push({ label: "Move to Favorites", icon: "star", onChoose: act(() => runAction("tab-organizer.setSection", { id, section: "favorites" })) });
    }
    if (row.section !== "pinned") {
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
