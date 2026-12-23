// How tabs and folders are arranged, without saving or reading anything. Like the
// rest of this mod, it knows an order, and never how that is drawn.
//
// There are three sections. A view may show them as it likes, or treat two as one:
// - `favorites`: tabs only. Each keeps its pinned page, and stays when its tab closes.
// - `pinned`: tabs and folders. The same, also for the tabs in a pinned folder.
// - `normal`: tabs and folders. A tab here is gone when it closes.

/**
 * @typedef {"favorites" | "pinned" | "normal"} Section
 * @typedef {{ url: string, title: string }} PinnedPage
 */

/**
 * What is saved for one tab. `position` is compared with that of every other item. A tab in
 * a folder has no `section` of its own: it has that of its folder. Tabs saved before there were
 * sections have `pinned` in its place, which meant `favorites`.
 * `name` is one that you gave the tab, which lists show instead of the title of its page. It stays
 * when the page changes, and when a pin is closed and opened again.
 * @typedef {{ id?: string, type: "tab", tabId: string, folder: string | null, section?: Section | null, pinned?: boolean, pinnedPage?: PinnedPage | null, name?: string | null, position: number }} SavedTab
 * @typedef {{ id?: string, type: "folder", name: string, section?: "pinned" | "normal", position: number }} SavedFolder
 * @typedef {SavedTab | SavedFolder} SavedItem
 */

/**
 * `id` is that of the tab, or of the folder. A tab that isn't open is a pin whose tab closed.
 * @typedef {{ type: "tab", id: string, isOpen: boolean }} Tab
 * @typedef {{ type: "folder", id: string, name: string, tabs: Tab[] }} Folder
 */

/**
 * Favorites are never in a folder.
 * @typedef {{ favorites: Tab[], pinned: (Tab | Folder)[], normal: (Tab | Folder)[] }} Arrangement
 */

/**
 * One tab or folder, as `listItems` arranges it. `pinnedPage` is `null` in the normal section.
 * `name` is `null` unless the tab was given one.
 * @typedef {{ type: "tab", id: string, folder: string | null, section: Section, pinnedPage: PinnedPage | null, name: string | null, isOpen: boolean }} TabItem
 * @typedef {{ type: "folder", id: string, name: string, section: "pinned" | "normal" }} FolderItem
 */

/**
 * One tab as views get it: arranged, and with what a list draws of it, from the open tabs at the
 * same moment, so that a view never has to read them itself.
 * - `url`: of its page, or of its pinned page if it is closed.
 * - `title`: its name, or else the title of its page, or its address. Closed: of its pinned page.
 * - `live`: as `Tab.live`, or `null` if it is closed.
 * - `certificate`: as `Tab.certificate`, or `null` without one.
 * - `hasLeftPinnedPage`: it is open and a pin, on another page than its pinned page. Another `#`
 *   part or a `/` at the end is the same page.
 * @typedef {TabItem & { url: string, title: string, live: "none" | "loading" | "ready" | "unloaded" | null, certificate: import("core/tabs").Certificate | null, hasLeftPinnedPage: boolean }} TabItemForViews
 * @typedef {{ id: string, url: string, title: string, live: "none" | "loading" | "ready" | "unloaded", isLeftOutOfTabLists: boolean, certificate?: import("core/tabs").Certificate }} OpenTab
 *   What this needs of a `Tab` of `core/tabs`.
 */

/** In the order they are listed. */
export const SECTIONS = /** @type {const} */ (["favorites", "pinned", "normal"]);

/** @param {SavedTab} saved @returns {Section} */
export function readSectionOfSavedTab(saved) {
  if (saved.section && SECTIONS.includes(saved.section)) return saved.section;
  return saved.pinned === true ? "favorites" : "normal";
}

/** @param {SavedFolder} saved @returns {"pinned" | "normal"} */
function readSectionOfSavedFolder(saved) {
  return saved.section === "pinned" ? "pinned" : "normal";
}

/**
 * Open tabs that nothing is saved about go at the end. Saved tabs that aren't open are left
 * out, unless they are pins: those are there, closed.
 * @param {SavedItem[]} saved
 * @param {string[]} openTabs
 * @returns {Arrangement}
 */
export function arrange(saved, openTabs) {
  const isWaiting = new Set(openTabs);
  const inOrder = [...saved].sort((a, b) => a.position - b.position);
  /** @type {Arrangement} */
  const arrangement = { favorites: [], pinned: [], normal: [] };
  /** @type {Map<string, { folder: Folder, section: "pinned" | "normal" }>} */
  const folders = new Map();
  for (const item of inOrder) {
    if (item.type !== "folder") continue;
    /** @type {Folder} */
    const folder = { type: "folder", id: item.id, name: item.name, tabs: [] };
    folders.set(item.id, { folder, section: readSectionOfSavedFolder(item) });
  }
  /** Each tab only once, also if it was saved twice. */
  const isPlaced = new Set();
  for (const item of inOrder) {
    if (item.type === "folder") {
      const { folder, section } = folders.get(item.id);
      arrangement[section].push(folder);
      continue;
    }
    if (item.type !== "tab" || isPlaced.has(item.tabId)) continue;
    const inFolder = item.folder ? folders.get(item.folder) : undefined;
    const section = inFolder ? inFolder.section : readSectionOfSavedTab(item);
    const isOpen = isWaiting.delete(item.tabId);
    if (!isOpen && section === "normal") continue;
    isPlaced.add(item.tabId);
    const list = inFolder ? inFolder.folder.tabs : arrangement[section];
    list.push({ type: "tab", id: item.tabId, isOpen });
  }
  for (const id of openTabs) {
    if (isWaiting.has(id)) arrangement.normal.push({ type: "tab", id, isOpen: true });
  }
  return arrangement;
}

/**
 * Everything in one list, in order. The tabs of a folder come straight after it.
 * @param {Arrangement} arrangement
 * @param {Map<string, PinnedPage>} pinnedPages Of each pin, by the ID of its tab.
 * @param {Map<string, string>} names Of each tab that was given one, by the ID of its tab.
 * @returns {(TabItem | FolderItem)[]}
 */
export function listItems(arrangement, pinnedPages = new Map(), names = new Map()) {
  /** @returns {TabItem} */
  const listTab = (tab, folder, section) => ({
    type: "tab", id: tab.id, folder, section, isOpen: tab.isOpen,
    pinnedPage: section === "normal" ? null : pinnedPages.get(tab.id) ?? null,
    name: names.get(tab.id) ?? null,
  });
  return SECTIONS.flatMap((section) => arrangement[section].flatMap((item) =>
    item.type === "tab"
      ? [listTab(item, null, section)]
      : [
          /** @type {FolderItem} */ ({ type: "folder", id: item.id, name: item.name, section }),
          ...item.tabs.map((tab) => listTab(tab, item.id, section)),
        ]));
}

/**
 * Adds to each tab what views draw of it, from `openTabs`, which must be those that `items` was
 * arranged with. Leaves out tabs with `isLeftOutOfTabLists`, such as a glance's tab.
 * @param {(TabItem | FolderItem)[]} items
 * @param {readonly OpenTab[]} openTabs
 * @returns {(TabItemForViews | FolderItem)[]}
 */
export function describeItemsForViews(items, openTabs) {
  const openTabsById = new Map(openTabs.map((tab) => [tab.id, tab]));
  const isLeftOut = (item) => item.type === "tab" && openTabsById.get(item.id)?.isLeftOutOfTabLists === true;
  return items.filter((item) => !isLeftOut(item)).map((item) => {
    if (item.type === "folder") return item;
    const tab = (item.isOpen && openTabsById.get(item.id)) || null;
    const page = item.pinnedPage;
    return {
      ...item,
      url: tab?.url ?? page?.url ?? "",
      title: item.name || (tab ? tab.title || tab.url : page?.title || page?.url || ""),
      live: tab?.live ?? null,
      certificate: tab?.certificate ?? null,
      hasLeftPinnedPage: tab !== null && page !== null && !isSamePage(tab.url, page.url),
    };
  });
}

/** The same page, also with another #part or a / at the end. */
export function isSamePage(one, other) {
  const plain = (url) => url.replace(/#.*$/, "").replace(/\/$/, "");
  return plain(one) === plain(other);
}

/**
 * Puts a tab or folder straight after another, or first if `after` is `null`. With a `folder`,
 * the tab goes in there, and has its section. Otherwise it goes in `section`, or stays in its own.
 * Does nothing if what should move, or the folder, has gone.
 * @param {Arrangement} arrangement
 * @param {{ id: string, after: string | null, folder: string | null, section?: Section | null }} options
 */
export function moveItem(arrangement, { id, after, folder, section = null }) {
  const target = folder === null ? null : findFolder(arrangement, folder);
  if (target === undefined || id === after) return;
  const from = findListWith(arrangement, id);
  if (!from) return;
  const index = from.findIndex((item) => item.id === id);
  const item = from[index];
  if (target && item.type === "folder") throw new Error("a folder can't go in a folder");
  if (!target && item.type === "folder" && section === "favorites") {
    throw new Error("a folder can't be a favorite");
  }
  from.splice(index, 1);
  const to = target?.tabs ?? arrangement[section ?? findSectionOfList(arrangement, from)];
  to.splice(findIndexAfter(arrangement, to, after), 0, item);
}

/**
 * Puts a tab or folder in another section: at the end of a pinned one, or first in `normal`. A tab
 * leaves its folder.
 * @param {Arrangement} arrangement
 * @param {{ id: string, section: Section }} options
 */
export function changeSection(arrangement, { id, section }) {
  const from = findListWith(arrangement, id);
  if (!from || from === arrangement[section]) return;
  const item = from.find((each) => each.id === id);
  if (item.type === "folder" && section === "favorites") throw new Error("a folder can't be a favorite");
  from.splice(from.indexOf(item), 1);
  // Favorites are only tabs, as checked above.
  const to = /** @type {(Tab | Folder)[]} */ (arrangement[section]);
  if (section === "normal") to.unshift(item);
  else to.push(item);
}

/**
 * Puts a tab that was opened from another below that one and below others that came from it, so
 * they stay in the order they were opened. In a normal folder, it goes in that folder. One that
 * was opened from a pin isn't one: it comes first among the normal ones.
 * @param {Arrangement} arrangement
 * @param {string} id
 * @param {Map<string, string | undefined>} openers For each open tab, the one it was opened from.
 */
export function placeBelowOpener(arrangement, id, openers) {
  const opener = openers.get(id);
  const list = findListWith(arrangement, opener);
  if (!list) return;
  const isPin = findSectionOfList(arrangement, list) !== "normal";
  const siblings = (isPin ? arrangement.normal : list).filter((item) => item.id !== id);
  let index = isPin ? 0 : siblings.findIndex((item) => item.id === opener) + 1;
  while (index < siblings.length && openers.get(siblings[index].id) === opener) index += 1;
  const folder = isPin ? undefined : arrangement.normal.find((item) => item.type === "folder" && item.tabs === list);
  moveItem(arrangement, { id, after: siblings[index - 1]?.id ?? null, folder: folder?.id ?? null, section: "normal" });
}

/**
 * The tabs in it take its place, in its section.
 * @param {Arrangement} arrangement
 * @param {string} id
 */
export function dissolveFolder(arrangement, id) {
  for (const list of [arrangement.pinned, arrangement.normal]) {
    const index = list.findIndex((item) => item.id === id && item.type === "folder");
    const folder = list[index];
    if (folder?.type === "folder") list.splice(index, 1, ...folder.tabs);
  }
}

/**
 * The saved items that must change so that `arrange()` gives this arrangement again.
 * @param {Arrangement} arrangement
 * @param {SavedItem[]} saved
 * @param {Map<string, PinnedPage>} pinnedPages Of each pin, by the ID of its tab.
 * @returns {SavedItem[]}
 */
export function findChanges(arrangement, saved, pinnedPages) {
  const known = new Map(saved.map((item) => [item.type === "tab" ? item.tabId : item.id, item]));
  return listItems(arrangement, pinnedPages).flatMap((item, position) => {
    const before = known.get(item.id);
    const now = item.type === "tab"
      ? {
          type: item.type, tabId: item.id, folder: item.folder,
          section: item.folder === null ? item.section : null,
          pinnedPage: item.pinnedPage, position,
        }
      : { type: item.type, name: item.name, section: item.section, position };
    const isSame = before !== undefined && !("pinned" in before)
      && Object.entries(now).every(([name, value]) => isSameValue(before[name], value));
    if (isSame) return [];
    // Another version of this mod may have saved more fields. `pinned` is now `section`.
    const { pinned, ...kept } = /** @type {Partial<SavedTab>} */ (before ?? {});
    return [/** @type {SavedItem} */ ({ ...kept, ...now })];
  });
}

/** Missing and `null` are the same, and a pinned page is compared by what is in it. */
function isSameValue(before, now) {
  if (before === undefined || before === null) return now === null || now === undefined;
  if (typeof now === "object" && now !== null) return JSON.stringify(before) === JSON.stringify(now);
  return before === now;
}

/** @returns {Folder | undefined} */
function findFolder({ pinned, normal }, id) {
  const folder = [...pinned, ...normal].find((item) => item.id === id);
  return folder?.type === "folder" ? folder : undefined;
}

/**
 * @param {Arrangement} arrangement
 * @param {string} id
 * @returns {(Tab | Folder)[] | undefined}
 */
function findListWith({ favorites, pinned, normal }, id) {
  const folders = [...pinned, ...normal].flatMap((item) => (item.type === "folder" ? [item.tabs] : []));
  return [favorites, pinned, normal, ...folders].find((list) => list.some((item) => item.id === id));
}

/**
 * The section that a list is in, also for the tabs of a folder.
 * @param {Arrangement} arrangement
 * @param {(Tab | Folder)[]} list
 * @returns {Section}
 */
export function findSectionOfList(arrangement, list) {
  for (const section of SECTIONS) {
    if (arrangement[section] === list) return section;
    if (arrangement[section].some((item) => item.type === "folder" && item.tabs === list)) return section;
  }
  return "normal";
}

/**
 * @param {Arrangement} arrangement
 * @param {(Tab | Folder)[]} list
 * @param {string | null} after
 */
function findIndexAfter(arrangement, list, after) {
  if (after === null) return 0;
  const index = list.findIndex((item) => item.id === after);
  if (index !== -1) return index + 1;
  // It is in another list. Then as near to it as this one allows.
  const listOfAfter = findListWith(arrangement, after);
  if (!listOfAfter) return list.length;
  const sectionOfAfter = SECTIONS.indexOf(findSectionOfList(arrangement, listOfAfter));
  const sectionOfList = SECTIONS.indexOf(findSectionOfList(arrangement, list));
  if (sectionOfAfter < sectionOfList) return 0;
  if (sectionOfAfter > sectionOfList) return list.length;
  const folder = list.findIndex((item) => item.type === "folder" && item.tabs === listOfAfter);
  return folder === -1 ? list.length : folder + 1;
}
