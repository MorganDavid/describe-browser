// How tabs and folders are arranged, without saving or reading anything. Like the
// rest of this mod, it knows an order, and never how that is drawn.

/**
 * What is saved for one tab. `position` is compared with that of every other item.
 * @typedef {{ id?: string, type: "tab", tabId: string, folder: string | null, pinned: boolean, position: number }} SavedTab
 * @typedef {{ id?: string, type: "folder", name: string, position: number }} SavedFolder
 * @typedef {SavedTab | SavedFolder} SavedItem
 */

/**
 * `id` is that of the tab, or of the folder.
 * @typedef {{ type: "tab", id: string }} Tab
 * @typedef {{ type: "folder", id: string, name: string, tabs: Tab[] }} Folder
 */

/**
 * Pinned tabs come first, and are never in a folder.
 * @typedef {{ pinned: Tab[], others: (Tab | Folder)[] }} Arrangement
 */

/**
 * One tab or folder, as views get it.
 * @typedef {{ type: "tab", id: string, folder: string | null, pinned: boolean }} TabItem
 * @typedef {{ type: "folder", id: string, name: string }} FolderItem
 */

/**
 * Open tabs that nothing is saved about go at the end. Saved ones that aren't open
 * are left out.
 * @param {SavedItem[]} saved
 * @param {string[]} openTabs
 * @returns {Arrangement}
 */
export function arrange(saved, openTabs) {
  const isWaiting = new Set(openTabs);
  const inOrder = [...saved].sort((a, b) => a.position - b.position);
  /** @type {Arrangement} */
  const arrangement = { pinned: [], others: [] };
  /** @type {Map<string, Folder>} */
  const folders = new Map();
  for (const item of inOrder) {
    if (item.type === "folder") folders.set(item.id, { type: "folder", id: item.id, name: item.name, tabs: [] });
  }
  for (const item of inOrder) {
    if (item.type === "folder") {
      arrangement.others.push(folders.get(item.id));
    } else if (item.type === "tab" && isWaiting.delete(item.tabId)) {
      const list = item.pinned ? arrangement.pinned : folders.get(item.folder)?.tabs ?? arrangement.others;
      list.push({ type: "tab", id: item.tabId });
    }
  }
  for (const id of openTabs) {
    if (isWaiting.has(id)) arrangement.others.push({ type: "tab", id });
  }
  return arrangement;
}

/**
 * Everything in one list, in order. The tabs of a folder come straight after it.
 * @param {Arrangement} arrangement
 * @returns {(TabItem | FolderItem)[]}
 */
export function listItems({ pinned, others }) {
  /** @returns {TabItem} */
  const listTab = (tab, folder, pinned) => ({ type: "tab", id: tab.id, folder, pinned });
  return [
    ...pinned.map((tab) => listTab(tab, null, true)),
    ...others.flatMap((item) =>
      item.type === "tab"
        ? [listTab(item, null, false)]
        : [
            /** @type {FolderItem} */ ({ type: "folder", id: item.id, name: item.name }),
            ...item.tabs.map((tab) => listTab(tab, item.id, false)),
          ]),
  ];
}

/**
 * Puts a tab or folder straight after another, or first if `after` is `null`. A
 * pinned tab stays pinned, unless it goes in a folder. Does nothing if what should
 * move, or the folder, has gone.
 * @param {Arrangement} arrangement
 * @param {{ id: string, after: string | null, folder: string | null }} options
 */
export function moveItem(arrangement, { id, after, folder }) {
  const target = folder === null ? null : findFolder(arrangement, folder);
  if (target === undefined || id === after) return;
  const from = findListWith(arrangement, id);
  if (!from) return;
  const index = from.findIndex((item) => item.id === id);
  const item = from[index];
  if (target && item.type === "folder") throw new Error("a folder can't go in a folder");
  from.splice(index, 1);
  const to = target?.tabs ?? (from === arrangement.pinned ? arrangement.pinned : arrangement.others);
  to.splice(findIndexAfter(arrangement, to, after), 0, item);
}

/**
 * Puts a tab in the folder of the tab it was opened from, below that one and below
 * others that came from it. So they stay in the order they were opened.
 * @param {Arrangement} arrangement
 * @param {string} id
 * @param {Map<string, string | undefined>} openers For each open tab, the one it was opened from.
 */
export function placeBelowOpener(arrangement, id, openers) {
  const opener = openers.get(id);
  const list = findListWith(arrangement, opener);
  if (!list) return;
  const isPinned = list === arrangement.pinned;
  // One that was opened from a pinned tab comes first behind those.
  const siblings = (isPinned ? arrangement.others : list).filter((item) => item.id !== id);
  let index = isPinned ? 0 : siblings.findIndex((item) => item.id === opener) + 1;
  while (index < siblings.length && openers.get(siblings[index].id) === opener) index += 1;
  const folder = arrangement.others.find((item) => item.type === "folder" && item.tabs === list);
  moveItem(arrangement, { id, after: siblings[index - 1]?.id ?? null, folder: folder?.id ?? null });
}

/**
 * @param {Arrangement} arrangement
 * @param {{ tabId: string, on: boolean }} options
 */
export function pinTab(arrangement, { tabId, on }) {
  const from = findListWith(arrangement, tabId);
  if (!from || (from === arrangement.pinned) === on) return;
  const [tab] = from.splice(from.findIndex((item) => item.id === tabId), 1);
  if (tab.type === "folder") throw new Error("a folder can't be pinned");
  if (on) arrangement.pinned.push(tab);
  else arrangement.others.unshift(tab);
}

/**
 * The tabs in it take its place.
 * @param {Arrangement} arrangement
 * @param {string} id
 */
export function dissolveFolder({ others }, id) {
  const index = others.findIndex((item) => item.id === id && item.type === "folder");
  const folder = others[index];
  if (folder?.type === "folder") others.splice(index, 1, ...folder.tabs);
}

/**
 * The saved items that must change so that `arrange()` gives this arrangement again.
 * @param {Arrangement} arrangement
 * @param {SavedItem[]} saved
 * @returns {SavedItem[]}
 */
export function findChanges(arrangement, saved) {
  const known = new Map(saved.map((item) => [item.type === "tab" ? item.tabId : item.id, item]));
  return listItems(arrangement).flatMap((item, position) => {
    const before = known.get(item.id);
    const now = item.type === "tab"
      ? { type: item.type, tabId: item.id, folder: item.folder, pinned: item.pinned, position }
      : { type: item.type, name: item.name, position };
    const isSame = before && Object.entries(now).every(([name, value]) => before[name] === value);
    // Another version of this mod may have saved more fields.
    return isSame ? [] : [/** @type {SavedItem} */ ({ ...before, ...now })];
  });
}

/** @returns {Folder | undefined} */
function findFolder({ others }, id) {
  const folder = others.find((item) => item.id === id);
  return folder?.type === "folder" ? folder : undefined;
}

/**
 * @param {Arrangement} arrangement
 * @param {string} id
 * @returns {(Tab | Folder)[] | undefined}
 */
function findListWith({ pinned, others }, id) {
  const folders = others.flatMap((item) => (item.type === "folder" ? [item.tabs] : []));
  return [pinned, others, ...folders].find((list) => list.some((item) => item.id === id));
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
  if (listOfAfter === arrangement.pinned) return 0;
  const folder = list.findIndex((item) => item.type === "folder" && item.tabs === listOfAfter);
  return folder === -1 ? list.length : folder + 1;
}
