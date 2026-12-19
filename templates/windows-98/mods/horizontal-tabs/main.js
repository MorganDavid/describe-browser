// Everything above the page: the bars of Internet Explorer, with the address, and below them the open tabs in
// a row. While you type an address, suggestions are below it. Click a tab to show it, middle-click it to
// close it, drag it to move it, or right-click it for a menu. Click a folder to hide or show its tabs.
// It works like `horizontal-tabs` of the template horizontal-tabs, and looks like Windows 98.
// The data mod `tab-organizer` remembers the order and folders. Without it, this is a plain row of tabs.
//
// Pinned tabs are the favorites: the toolbar and the menu Favorites list them, and pin or unpin the tab
// on screen. In the row they come first, and look like any other tab. `dropping.js` says what that means
// for dragging.
//
// To stay fast with many tabs:
// - Hovering is only a style (`hover` and `group_hover`), so it runs no code here.
// - Moving the mouse draws again only while something is dragged. See `dragging.js`.
// - Widths are left to the layout, so nothing is measured, and nothing here hears of a resize.

import { View, div, svg } from "gpui-kit";
import { h_flex, v_flex } from "gpui-base";
import { runAction } from "core/actions";
import {
  renderDownloadsButton,
  renderWindowDragArea,
} from "core/component-library";
import { readFromDataMod } from "core/data";
import { getPanelPosition } from "core/panel";
import { closeTab, getOpenTabs, getShownTab, openTab, reloadTab, showTab } from "core/tabs";
import { getTheme } from "core/theme";
import { IconButton, Image, SiteIcon, TextField, TextFieldState } from "core/ui";
import { AddressField } from "./address-field.js";
import { BarsOfInternetExplorer } from "./bars-of-internet-explorer.js";
import { ContextMenu, renderWithRightClickMenu } from "./context-menu.js";
import { Dragging } from "./dragging.js";
import { END, planDrop } from "./dropping.js";
import { raised, raisedTab, renderRaisedButton, renderSmallCloseButton, sunken } from "./windows-98.js";

/** The mod `new-tab`. `tab-opener` opens it too, when the browser starts without tabs. */
const NEW_TAB_ADDRESS = "mod://new-tab";

const ITEM_HEIGHT = 27;
/** The tab on screen is a bit higher than the others. */
const HEIGHT_OF_SHOWN_TAB = 31;
const ITEM_ROUNDING = 3;
/** Every tab becomes narrower if there are many, so that all of them always fit. */
const WIDEST_TAB = 210;
/** So that some of its title can still be read. */
const NARROWEST_SHOWN_TAB = 130;
const WIDEST_FOLDER_NAME = 130;
const MENU_WIDTH = 250;

/**
 * For everything that isn't blank. Behind the whole row of tabs is an area that moves the window, and it
 * would hear of a press on a tab or button too.
 */
const keepPress = (_event, cx) => cx.stop_propagation();

/**
 * @typedef {import("core/tabs").Tab} Tab
 * @typedef {{ type: "tab", id: string, folder: string | null, pinned: boolean, tab: Tab }} TabItem
 * @typedef {{ type: "folder", id: string, name: string }} FolderItem
 * @typedef {TabItem | FolderItem} Item
 */

export default class HorizontalTabs extends View {
  /** What others can ask for, such as `shortcuts.json`. */
  actions = {
    openNewTab: () => this.openNewTab(),
    focusAddressField: () => this.addressField.startTyping(getAddress(getShownTab())),
    /** The mod `new-tab` asks for this. What you are typing already stays. */
    startTypingInNewTab: () => {
      if (!this.addressField.isTyping && isNewTab(getShownTab())) this.addressField.startTyping("");
    },
    /** `place` counts from 1, over the tabs that you see. */
    showTabAtPlace: ({ place }) => this.showTabInList((tabs) => tabs[place - 1]),
    showLastTab: () => this.showTabInList((tabs) => tabs[tabs.length - 1]),
  };

  init(_props, cx) {
    this.addressField = new AddressField(cx);
    this.dragging = new Dragging();
    this.contextMenu = new ContextMenu();
    this.bars = new BarsOfInternetExplorer({
      menu: this.contextMenu,
      addressField: this.addressField,
      openNewTab: () => this.openNewTab(),
      findPinnedTabs: () => this.items.flatMap((item) => item.type === "tab" && item.pinned ? [item.tab] : []),
      run: (cx, act) => this.change(cx, act),
    });
    /** Why the last change failed. */
    this.problem = "";
    /** Every tab and folder, in order, from the last time it was drawn. @type {Item[]} */
    this.items = [];
    /** The IDs of folders whose tabs are hidden. @type {Set<string>} */
    this.closedFolders = new Set();
    /** The ID of the tab that the middle button went down on. @type {string | null} */
    this.middlePressedId = null;
    /** The ID of the folder that gets another name. @type {string | null} */
    this.renamedFolderId = null;
    this.folderNameField = TextFieldState.new("Name of the folder");
    this.folderNameField.on("submit", (event, cx) => this.finishRenamingFolder(cx));
  }

  render() {
    const { status, data } = readFromDataMod("tab-organizer", "items");
    const shownTab = getShownTab();
    this.canArrange = status === "ready";
    this.shownId = shownTab?.id ?? null;
    this.items = joinWithOpenTabs(data ?? [], getOpenTabs());
    const held = this.dragging.isDragging
      ? this.items.find(({ id }) => id === this.dragging.heldId)
      : undefined;
    const problem = this.addressField.problem || this.problem;

    return v_flex().relative().size_full()
      .child(this.bars.render(problem, getAddress(shownTab)))
      .child(this.renderRowOfTabs(held))
      .children(renderLinesTowardWhatIsBeside());
  }

  /** @param {Item} [held] What is dragged. */
  renderRowOfTabs(held) {
    return h_flex().id("bar").relative().w_full().flex_1().min_h_0().items_end().px(6)
      .when(held !== undefined, (bar) => bar.cursor_grabbing())
      // Outside this bar nobody tells it that the button went up. It is low, so the mouse leaves it
      // easily, and then what is dragged goes where the line was.
      .on_hover((isHovered, cx) => {
        if (!isHovered) this.drop(cx);
      })
      .on_mouse_move(({ local_position }, cx) => {
        if (this.dragging.follow(local_position.x)) cx.notify();
      })
      .on_mouse_up("left", (event, cx) => this.drop(cx))
      // First, so that it is behind everything. Every blank part is this one.
      .child(renderWindowDragArea().absolute().top(0).left(0).size_full())
      .child(this.renderTabs())
      .child(this.renderNewTabButton())
      // The blank part, which is never all gone, so that the window can always be moved.
      .child(div().id("behind-tabs").flex_1().min_w(32).h_full()
        .on_mouse_move((event, cx) => this.aimBehindEverything(cx)))
      .child(this.renderButtonsAtTheRight())
      .when(held !== undefined, (bar) => bar.child(this.renderHeldItem(held)));
  }

  renderNewTabButton() {
    return div().id("place-of-new-tab-button").flex_none().ml(4).on_mouse_down("left", keepPress)
      .on_mouse_move((event, cx) => this.aimBehindEverything(cx))
      .child(renderRaisedButton("new-tab", IconButton.new("new-tab", "plus").small().tooltip("New tab")
        .on_click(() => this.openNewTab())));
  }

  renderButtonsAtTheRight() {
    return h_flex().flex_none().gap(2).on_mouse_down("left", keepPress)
      .when(this.canArrange, (buttons) => buttons.child(
        renderRaisedButton("new-folder", IconButton.new("new-folder", "folder-plus").small().tooltip("New folder")
          .on_click((event, cx) => this.createFolder(cx)))))
      .child(renderRaisedButton("downloads", renderDownloadsButton()));
  }

  /** It is as wide as its tabs, and those become narrower if that is too wide. */
  renderTabs() {
    const items = this.items.filter((item) => this.isVisible(item));
    return h_flex().min_w_0().h_full().items_end().gap(1)
      .children(items.map((item) => this.renderPlace(item)));
  }

  /** The tab on screen stays in the row when its folder is closed. */
  isVisible(item) {
    return item.type === "folder" || !this.closedFolders.has(item.folder) || item.id === this.shownId;
  }

  /**
   * Where an item is. It hears the mouse, and has the line that shows where something would go.
   * @param {Item} item
   */
  renderPlace(item) {
    const isTab = item.type === "tab";
    const part = this.dragging.target?.id === item.id ? this.dragging.target.part : null;
    const place = this.giveWidth(item, h_flex().id(`place-${item.id}`).relative().items_end());
    const isInFolder = item.type === "folder" || item.folder !== null;
    return place
      .when(this.dragging.isDragging && this.dragging.heldId === item.id, (place) => place.opacity(0.35))
      .on_mouse_down("left", (event, cx) => {
        keepPress(event, cx);
        // The name of a folder may be a text field now.
        if (this.canArrange && this.renamedFolderId !== item.id) this.dragging.hold(item.id, event);
      })
      .on_mouse_down("right", () => this.dragging.letGo())
      .on_mouse_move((event, cx) => {
        if (this.dragging.aimAtItem(this.items, item, event)) cx.notify();
      })
      .when(isTab, (place) => this.closeOnMiddleClick(item.id, place))
      .child(this.renderWithMenu(item, isTab ? this.renderTab(item) : this.renderFolder(item, part)))
      // A line under a folder and all of its tabs.
      .when(isInFolder, (place) => place.child(
        div().absolute().left(0).right(-1).bottom(0).h(2).bg(getTheme().primary)))
      .when(part === "before", (place) => place.child(renderDropLine().left(-1)))
      .when(part === "after", (place) => place.child(renderDropLine().right(-1)));
  }

  giveWidth(item, place) {
    if (item.type === "folder") return place.flex_none();
    if (item.id === this.shownId) return place.w(WIDEST_TAB).min_w(NARROWEST_SHOWN_TAB).flex_shrink(1);
    return place.w(WIDEST_TAB).min_w_0().flex_shrink(1);
  }

  /** Only if the button also goes up on the same tab, so you can still change your mind. */
  closeOnMiddleClick(id, place) {
    return place
      .on_mouse_down("middle", () => {
        this.middlePressedId = id;
      })
      .on_mouse_up("middle", () => {
        const isSameTab = this.middlePressedId === id;
        this.middlePressedId = null;
        if (isSameTab) closeTab(id);
      });
  }

  renderWithMenu(item, content) {
    if (this.renamedFolderId === item.id) return content;
    const listChoices = () => item.type === "folder" ? this.listFolderChoices(item) : this.listTabChoices(item);
    return renderWithRightClickMenu(this.contextMenu, item.id, content, listChoices, { width: MENU_WIDTH })
      .when(item.type === "tab", (around) => around.flex_1().min_w_0());
  }

  /** @param {TabItem} item */
  renderTab(item) {
    return item.id === this.shownId ? this.renderShownTab(item) : this.renderOtherTab(item);
  }

  /** @param {TabItem} item */
  renderShownTab({ id, tab }) {
    const title = tab.title || tab.url;
    return h_flex().id(id).w_full().min_w_0().h(HEIGHT_OF_SHOWN_TAB).items_center().px(9).gap(6)
      .rounded_t(ITEM_ROUNDING).bg(getTheme().surface).shadow(raisedTab()).tooltip(title)
      .child(this.renderIconOfTab(tab))
      .child(div().flex_1().min_w_0().truncate().font_bold().child(title))
      .child(this.renderCloseButton(id))
      .on_click(() => this.showClickedTab(tab));
  }

  /**
   * The × is over the end of the title, and inside the part that is cut off. So a tab that is only as
   * wide as its icon has none, and can't be closed by accident.
   * @param {TabItem} item
   */
  renderOtherTab({ id, tab }) {
    const theme = getTheme();
    const title = tab.title || tab.url;
    return h_flex().id(id).group("tab").w_full().min_w_0().h(ITEM_HEIGHT).items_center().overflow_hidden()
      .rounded_t(ITEM_ROUNDING).pl(9).gap(6).bg(theme.surface).shadow(raisedTab()).tooltip(title)
      .hover((box) => box.bg(theme.accent))
      .child(this.renderIconOfTab(tab))
      .child(h_flex().relative().flex_1().min_w_0().h_full().items_center().overflow_hidden()
        // Grey, like a disabled item: its page was unloaded to save memory, and comes back when it is shown.
        .child(div().flex_1().min_w_0().pr(8).truncate()
          .when(tab.live === "unloaded", (text) => text.text_color(theme.muted_foreground))
          .child(title))
        .child(this.renderCloseButton(id).absolute().top(6).right(8).opacity(0).group_hover("tab", (button) => button.opacity(1))))
      .on_click(() => this.showClickedTab(tab));
  }

  renderIconOfTab(tab) {
    return isNewTab(tab)
      ? Image.new("windows-98/icons/html-16.png").size(16)
      : SiteIcon.new(tab.url).flex_none();
  }

  /** A press on it isn't a press on the tab. */
  renderCloseButton(id) {
    return div().flex_none().on_mouse_down("left", keepPress).child(
      renderSmallCloseButton(`close-${id}`, "Close", () => closeTab(id)));
  }

  /**
   * It can only be closed if that hides something. The tab on screen always stays, so a folder with only
   * that one, or with none, has no arrow and does nothing when you click it.
   * @param {FolderItem} folder
   * @param {import("./dropping.js").Target["part"] | null} part
   */
  renderFolder({ id, name }, part) {
    const theme = getTheme();
    if (this.renamedFolderId === id) return this.renderFolderNameField();
    const countToHide = this.items.filter((item) =>
      item.type === "tab" && item.folder === id && item.id !== this.shownId).length;
    const canClose = countToHide > 0;
    const isClosed = canClose && this.closedFolders.has(id);
    return h_flex().id(id).h(ITEM_HEIGHT).items_center().px(8).gap(6).bg(theme.surface).shadow(raised())
      .when(part === "inside", (chip) => chip.bg(theme.background))
      .child(Image.new(`windows-98/icons/${isClosed ? "folder" : "folder-open"}-16.png`).size(16))
      .child(div().max_w(WIDEST_FOLDER_NAME).truncate().font_medium().child(name))
      .when(isClosed, (chip) => chip.child(
        div().flex_none().text_size(12).text_color(theme.muted_foreground).child(`+${countToHide}`)))
      .when(canClose, (chip) => chip
        .child(svg(`icons/${isClosed ? "chevron-right" : "chevron-left"}.svg`).flex_none().size(13)
          .text_color(theme.muted_foreground))
        .tooltip(isClosed ? "Show its tabs" : "Hide its tabs")
        .hover((chip) => chip.bg(theme.accent))
        .on_click((event, cx) => this.openOrCloseFolder(id, cx)));
  }

  openOrCloseFolder(id, cx) {
    // A drag that ends where it began is a click too.
    if (this.dragging.isDragging) return;
    if (!this.closedFolders.delete(id)) this.closedFolders.add(id);
    cx.notify();
  }

  renderFolderNameField() {
    return div().id("folder-name").w(WIDEST_FOLDER_NAME + 30)
      .on_mouse_down_out((event, cx) => this.finishRenamingFolder(cx))
      .on_key_down((event, cx) => {
        if (event.keystroke !== "escape") return;
        this.renamedFolderId = null;
        cx.notify();
      })
      .bg(getTheme().background).shadow(sunken()).px(4)
      .child(TextField.new(this.folderNameField).plain().accessibility_label("Name of the folder").h(ITEM_HEIGHT));
  }

  /** A copy of what is dragged, that follows the mouse along the bar. */
  renderHeldItem(held) {
    const theme = getTheme();
    const { mouseX, grabbedAt, heldWidth } = this.dragging;
    const width = Math.min(heldWidth, WIDEST_TAB);
    // A tab on screen is wider than its copy, so the copy must not be left behind.
    const left = mouseX - Math.min(grabbedAt, width - 8);
    return h_flex().absolute().bottom(0).left(left).w(width).h(ITEM_HEIGHT).items_center().overflow_hidden()
      .bg(theme.surface).shadow(raised()).opacity(0.95)
      .px(9).gap(8)
      .child(held.type === "folder"
        ? Image.new("windows-98/icons/folder-16.png").size(16)
        : this.renderIconOfTab(held.tab))
      .child(div().flex_1().min_w_0().truncate()
        .child(held.type === "folder" ? held.name : held.tab.title || held.tab.url));
  }

  /** @param {TabItem} item */
  listTabChoices({ id, tab }) {
    const others = this.items.filter((item) => item.type === "tab" && item.id !== id && !item.pinned);
    const choices = [
      { label: "Reload", image: "toolbar-colour/refresh.png", onChoose: () => reloadTab(id) },
    ];
    // There is only one blank tab.
    if (!isNewTab(tab)) {
      choices.push({ label: "Duplicate", image: "toolbar-colour/copy.png", onChoose: () => openTab(tab.url, { openerId: id }) });
    }
    if (this.canArrange) {
      choices.push({
        label: "Put in a new folder",
        image: "toolbar-colour/new-folder.png",
        onChoose: (cx) => this.createFolder(cx, id),
      });
    }
    choices.push({ label: "Close", image: "toolbar-colour/delete.png", onChoose: () => closeTab(id) });
    if (others.length > 0) {
      choices.push({
        label: "Close others, keep favorites",
        image: "toolbar-colour/delete.png",
        onChoose: () => others.forEach((other) => closeTab(other.id)),
      });
    }
    return choices;
  }

  /** @param {FolderItem} folder */
  listFolderChoices({ id, name }) {
    return [
      { label: "Rename", image: "toolbar-colour/edit.png", onChoose: (cx) => this.startRenamingFolder(id, name, cx) },
      {
        label: "Remove, but keep its tabs",
        image: "toolbar-colour/delete.png",
        onChoose: (cx) => this.change(cx, () => runAction("tab-organizer.removeFolder", { id })),
      },
    ];
  }

  /**
   * There is never more than one blank tab: if one is open, you go there. The page doesn't get the
   * keyboard, so nothing is lost if you type at once. These happen in this order, just after the event.
   */
  openNewTab() {
    // What you are typing there already stays.
    if (isNewTab(getShownTab()) && this.addressField.isTyping) return;
    const openNewTab = getOpenTabs().find(isNewTab);
    if (openNewTab) return this.showTab(openNewTab);
    const id = openTab(NEW_TAB_ADDRESS, { show: false });
    showTab(id, { focusPage: false });
    this.addressField.startTyping("");
  }

  /** A drag that ends where it began is a click too. @param {Tab} tab */
  showClickedTab(tab) {
    if (!this.dragging.isDragging) this.showTab(tab);
  }

  /** In a blank tab, there is nothing to do but type. @param {Tab} tab */
  showTab(tab) {
    showTab(tab.id, { focusPage: !isNewTab(tab) });
    if (isNewTab(tab)) this.addressField.startTyping("");
  }

  /** @param {(tabs: TabItem[]) => TabItem | undefined} choose */
  showTabInList(choose) {
    const tabs = /** @type {TabItem[]} */ (
      this.items.filter((item) => item.type === "tab" && this.isVisible(item)));
    const item = choose(tabs);
    if (item) this.showTab(item.tab);
  }

  /** With a tab, the folder takes the place of that tab, which goes in it. */
  createFolder(cx, tabId = null) {
    const name = "New folder";
    const item = this.items.find(({ id }) => id === tabId);
    this.change(cx, async (cx) => {
      const id = await runAction("tab-organizer.createFolder", { name });
      if (item?.type === "tab") {
        // A new folder is already just behind those that are pinned.
        if (!item.pinned) await runAction("tab-organizer.move", { id, after: item.folder ?? item.id });
        await runAction("tab-organizer.move", { id: item.id, folder: id });
      }
      this.startRenamingFolder(id, name, cx);
    });
  }

  startRenamingFolder(id, name, cx) {
    this.renamedFolderId = id;
    this.folderNameField.set_value(name);
    this.folderNameField.focus();
    cx.notify();
    cx.spawn(async (cx) => {
      // The new text would undo the selection.
      await cx.sleep(0);
      this.folderNameField.select_all();
      cx.notify();
    });
  }

  finishRenamingFolder(cx) {
    const id = this.renamedFolderId;
    if (id === null) return;
    this.renamedFolderId = null;
    this.change(cx, () => runAction("tab-organizer.renameFolder", { id, name: this.folderNameField.value() }));
    cx.notify();
  }

  aimBehindEverything(cx) {
    if (this.dragging.aim(this.items, { id: END, part: "before" })) cx.notify();
  }

  drop(cx) {
    const { heldId, target, isDragging } = this.dragging;
    this.dragging.letGo();
    if (!isDragging) return;
    cx.notify();
    const plan = planDrop(this.items, heldId, target);
    if (!plan) return;
    const { unpin, after, folder } = plan;
    this.change(cx, async () => {
      if (unpin) await runAction("tab-organizer.setPinned", { tabId: heldId, on: false });
      await runAction("tab-organizer.move", { id: heldId, after, folder });
    });
  }

  /** Runs actions, and shows why if one fails. @param {(cx: any) => Promise<unknown>} act */
  change(cx, act) {
    cx.spawn(async (cx) => {
      try {
        await act(cx);
        if (this.problem === "") return;
        this.problem = "";
      } catch (error) {
        this.problem = `That didn't work: ${error.message}`;
      }
      cx.notify();
    });
  }
}

/** Shows where something would go. A new one each time, because each call changes the same one. */
function renderDropLine() {
  return div().absolute().w(2).top(4).bottom(4).bg(getTheme().primary);
}

/** @param {Tab | null} tab */
function isNewTab(tab) {
  return tab?.url === NEW_TAB_ADDRESS;
}

/** What the address field shows for a tab. Nothing for a blank one. @param {Tab | null} tab */
function getAddress(tab) {
  return tab === null || isNewTab(tab) ? "" : tab.url;
}

/**
 * Titles come from the browser, and the arrangement from `tab-organizer`. A tab that just opened or
 * closed may not be in both yet.
 * @param {readonly (Omit<TabItem, "tab"> | FolderItem)[]} arranged
 * @param {readonly Tab[]} openTabs
 * @returns {Item[]}
 */
function joinWithOpenTabs(arranged, openTabs) {
  const waiting = new Map(openTabs.map((tab) => [tab.id, tab]));
  /** @type {Item[]} */
  const items = [];
  for (const item of arranged) {
    if (item.type === "folder") {
      items.push(item);
      continue;
    }
    const tab = waiting.get(item.id);
    if (tab) items.push({ ...item, tab });
    waiting.delete(item.id);
  }
  for (const tab of waiting.values()) {
    items.push({ type: "tab", id: tab.id, folder: null, pinned: false, tab });
  }
  return items;
}

/**
 * A line on each edge where something is beside this panel, such as the page, in the panel's own
 * outermost pixel, so that nothing in it moves. The browser draws no lines between panels: change
 * or remove these to change them. Dragging one still resizes the panel, if it can be resized.
 */
function renderLinesTowardWhatIsBeside() {
  const position = getPanelPosition();
  if (position?.type !== "docked") return [];
  const line = () => div().absolute().bg(getTheme().border);
  return [
    position.left && line().top(0).left(0).h_full().w(1),
    position.right && line().top(0).right(0).h_full().w(1),
    position.top && line().top(0).left(0).w_full().h(1),
    position.bottom && line().bottom(0).left(0).w_full().h(1),
  ].filter(Boolean);
}
