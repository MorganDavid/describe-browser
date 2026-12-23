// The list of tabs, as in Arc: favorites as tiles at the top, pinned tabs and folders, a line,
// and then the other tabs and folders. Click one to show it, middle-click it to close it, drag it
// to move it, or right-click it for a menu. Double-click a tab or folder, or choose Rename in its
// menu, to give it a name. Pins keep their pinned page, and stay when they are
// closed. One that has left its pinned page shows "icon / title": click the icon to go back. Click
// a favorite that is on screen to send it back to its pinned page.
// The data mod `tab-organizer` remembers all that. Without it, this is a plain list. What a list
// like this does with it is in `tab-list-for-vertical-tabs.js` of the component library.
// Above the list is what the address bar had: the address, and the buttons to go back and forward
// and to reload. Beside the buttons of the window is one that hides this panel. The downloads are
// at the bottom.

import { View, div, svg } from "gpui-kit";
import { h_flex, v_flex } from "gpui-base";
import { runAction } from "core/actions";
import {
  ContextMenu,
  PLACE_AFTER_EVERY_VERTICAL_TAB,
  PLACE_FOR_FIRST_FAVORITE,
  PLACE_FOR_FIRST_PINNED_TAB,
  arrangeTabsForVerticalTabs,
  closeTabInVerticalTabs,
  createFolderInVerticalTabs,
  isAmongFavorites,
  listChoicesForFolderInVerticalTabs,
  listChoicesForTabInVerticalTabs,
  planDropInVerticalTabs,
  renderBackAndForwardButtons,
  renderDownloadsButton,
  renderReloadButton,
  renderTabRowForVerticalTabs,
  renderWindowDragArea,
  renderWithRightClickMenu,
  showTabInVerticalTabs,
} from "core/component-library";
import { readFromDataMod } from "core/data";
import { getShownTab } from "core/tabs";
import { getTheme } from "core/theme";
import {
  IconButton,
  ListRow,
  SiteIcon,
  SystemTrafficLightButtons,
  TextField,
  TextFieldState,
} from "core/ui";
import { AddressField } from "./address-field.js";

/** A closed pin, or a tab whose page was unloaded to save memory. */
const OPACITY_OF_TAB_WITHOUT_PAGE = 0.55;
const FAVORITES_IN_A_ROW = 3;
/** How far the mouse must go, so that a click with an unsteady hand moves nothing. */
const PIXELS_BEFORE_DRAGGING = 5;
const MARGIN = 10;
const GAP_BETWEEN_FAVORITES = 8;
const FOLDER_INDENT = 16;
/** Around each row, in its place. Together they are the room between two rows. */
const SPACE_ABOVE_ROW = 3;
const SPACE_BELOW_ROW = 2;
/** How round the corners of a row of the list are. */
const ROW_ROUNDING = 8;

/** A colour between two others: `amount` 0 is `under`, 1 is `color`. */
const mix = (color, under, amount) => {
  const read = (hex, at) => parseInt(hex.slice(at, at + 2), 16);
  const channel = (at) => Math.round(read(color, at) * amount + read(under, at) * (1 - amount))
    .toString(16).padStart(2, "0");
  return /** @type {`#${string}`} */ (`#${channel(1)}${channel(3)}${channel(5)}`);
};
const WIDEST_MENU = 320;

/**
 * For everything that isn't blank. Behind the whole panel is an area that moves the window, and
 * it would hear of a press on a tab or button too.
 */
const keepPress = (_event, cx) => cx.stop_propagation();

export default class VerticalTabs extends View {
  /** What others can ask for, such as `shortcuts.json`. */
  actions = {
    focusAddressField: () => this.addressField.focus(),
  };

  init() {
    this.addressField = new AddressField();
    this.problem = "";
    /** The IDs of folders whose tabs are hidden. */
    this.closedFolders = new Set();
    /** The ID of what is held with the mouse, or `null`. */
    this.held = null;
    /** Whether it has moved far enough. */
    this.isDragging = false;
    /** Where the mouse is in this panel, where it went down, and how far from the left of the item. */
    this.mouse = { x: 0, y: 0 };
    this.start = null;
    this.grabbedAt = 0;
    /** Of this panel. It is only known once the mouse has been over it. */
    this.width = 250;
    /** The ID of the tab that the middle button went down on, or `null`. */
    this.middlePressed = null;
    /** Where it would go. @type {{ id: string, part: "before" | "after" | "inside" } | null} */
    this.target = null;
    this.contextMenu = new ContextMenu();
    /** The ID of the tab or folder whose name is a text field now, or `null`. */
    this.renamed = null;
    this.nameField = TextFieldState.new("Name");
    /** What the field had at first, and whether that was a name that the tab was given. */
    this.renamedTitle = "";
    this.renamedHadName = false;
    this.nameField.on("submit", (event, cx) => this.finishRenaming(cx));
  }

  render() {
    const { status, data } = readFromDataMod("tab-organizer", "items");
    const canArrange = status === "ready";
    // A glance isn't in the list: the tab that it came from stays selected.
    const sections = arrangeTabsForVerticalTabs(data, { leaveOut: (row) => row.hiddenTabKind === "glance" });
    this.items = sections.all;
    const shownId = getShownTab()?.id;
    const isVisible = (item) => this.isVisible(item, shownId);
    const pinned = sections.pinned.filter(isVisible);
    const normal = sections.normal.filter(isVisible);
    const held = this.isDragging ? this.items.find(({ id }) => id === this.held) : undefined;
    const isHoldingTab = held?.type === "tab";
    return v_flex().id("panel").relative().size_full()
      .when(held !== undefined, (panel) => panel.cursor_grabbing())
      // Outside this panel nobody tells it that the button went up.
      .on_hover((isHovered, cx) => {
        if (!isHovered) this.letGo(cx);
      })
      .on_mouse_move((event, cx) => this.followMouse(event, cx))
      .on_mouse_up("left", (event, cx) => this.drop(cx))
      // First, so that it is behind everything. Every blank part is this one.
      .child(renderWindowDragArea().absolute().top(0).left(0).size_full())
      .child(this.renderTop())
      .child(v_flex().id("tabs").flex_1().min_h_0().overflow_y_scroll()
        // The margins are in here, because on the part that scrolls they make it too tall, and
        // then it scrolls when everything fits.
        .child(v_flex().flex_none().px(10).pt(4).pb(10)
          .when(sections.favorites.length > 0, (list) =>
            list.child(this.renderFavorites(sections.favorites, shownId)))
          .when(sections.favorites.length === 0 && isHoldingTab, (list) => list.child(
            this.renderPlaceForFirstFavorite()))
          .children(pinned.map((item) => this.renderItem(item, canArrange, shownId)))
          .when(canArrange, (list) => list.child(this.renderLineBetweenPinnedAndOthers(pinned)))
          .child(div().id("place-new-tab").relative().on_mouse_down("left", keepPress)
            .child(ListRow.new("new-tab").icon("plus").label("New tab")
              .on_click((event, cx) =>
                this.change(cx, () => runAction("search-box.openFloatingPanel")))))
          .children(normal.map((item) => this.renderItem(item, canArrange, shownId)))
          .child(div().id("place-after-everything").relative().h(2)
            .when(this.target?.id === PLACE_AFTER_EVERY_VERTICAL_TAB, (place) =>
              place.child(this.renderLine().h(2).left(0).right(0).top(0)))))
        // Its height is what is left, because it would be as high as the list otherwise.
        .child(div().id("below").flex_1().h(0)
          .on_mouse_move((event, cx) => this.aim({ id: PLACE_AFTER_EVERY_VERTICAL_TAB, part: "before" }, cx))))
      .when(this.problem !== "", (panel) => panel.child(
        div().flex_none().px(12).py(8).text_color(getTheme().destructive).child(this.problem)))
      .child(this.renderBottomBar(canArrange))
      .when(held !== undefined, (panel) => panel.child(this.renderHeld(held)));
  }

  renderItem(item, canArrange, shownId) {
    if (this.renamed === item.id) return this.renderPlace(item, canArrange, this.renderNameField(item));
    return this.renderPlace(item, canArrange, item.type === "folder"
      ? this.renderFolder(item)
      : renderTabRowForVerticalTabs(item, {
          isShown: item.id === shownId,
          change: (cx, act) => this.change(cx, act),
        }));
  }

  /**
   * Pinned ones above it, others below. Dropping on it pins at the end, also when nothing is pinned
   * yet. It lights up while that is where a drop goes.
   */
  renderLineBetweenPinnedAndOthers(pinned) {
    const theme = getTheme();
    const lastPinned = pinned.filter((item) => item.type === "folder" || item.folder === null).at(-1);
    /** @type {{ id: string, part: "before" | "after" | "inside" }} */
    const target = lastPinned ? { id: lastPinned.id, part: "after" } : { id: PLACE_FOR_FIRST_PINNED_TAB, part: "inside" };
    const isAimedAt = this.target?.id === target.id && this.target?.part === target.part;
    // As high either way, so that nothing below it moves.
    return div().id("line-between-pinned-and-others").flex_none().py(isAimedAt ? 7 : 8)
      .on_mouse_move((event, cx) => this.aim(target, cx))
      .child(isAimedAt
        ? div().h(3).rounded(2).bg(theme.ring)
        : div().h(1).mx(6).bg(theme.border));
  }

  /** A copy of what is held, under the mouse. Among the pins, it looks like one. */
  renderHeld(held) {
    const theme = getTheme();
    const icon = held.type === "folder"
      ? svg("icons/folder.svg").flex_none().size(16).text_color(theme.muted_foreground)
      : SiteIcon.new(held.url);
    const box = h_flex().absolute().items_center().rounded(12).bg(theme.background)
      .border_1().border_color(theme.border).shadow_lg().opacity(0.95);
    const isFavorite = held.type === "tab"
      && (isAmongFavorites(this.items, this.target) || (held.section === "favorites" && this.target === null));
    if (isFavorite) {
      const width = this.measureFavorite();
      return box.w(width).h(48).left(this.mouse.x - width / 2).top(this.mouse.y - 24).justify_center()
        .child(icon);
    }
    const title = held.type === "folder" ? held.name : held.title;
    return box.w(this.width - 2 * MARGIN).h(36).px(10).gap(10)
      .left(this.mouse.x - this.grabbedAt).top(this.mouse.y - 18)
      .child(icon)
      .child(div().flex_1().min_w_0().truncate().child(title));
  }

  measureFavorite() {
    const gaps = GAP_BETWEEN_FAVORITES * (FAVORITES_IN_A_ROW - 1);
    return (this.width - 2 * MARGIN - gaps) / FAVORITES_IN_A_ROW;
  }

  /** Shows where something would go. */
  renderLine() {
    return div().absolute().rounded(1).bg(getTheme().ring);
  }

  /** Where the first favorite goes, while you drag a tab and there is none. */
  renderPlaceForFirstFavorite() {
    const theme = getTheme();
    const id = PLACE_FOR_FIRST_FAVORITE;
    const isAimedAt = this.target?.id === id;
    return h_flex().id(id).flex_none().h(48).mb(14).gap(8).items_center().justify_center().rounded(12)
      .border_1().border_dashed().border_color(isAimedAt ? theme.ring : theme.input)
      .when(isAimedAt, (zone) => zone.bg(theme.accent))
      .text_size(12).text_color(theme.muted_foreground)
      .on_mouse_move((event, cx) => this.aim({ id, part: "inside" }, cx))
      .child(svg("icons/star.svg").size(14).text_color(theme.muted_foreground))
      .child("Drop here for a favorite");
  }

  /** What the address bar had, because there is none in the layout. */
  renderTop() {
    return v_flex().flex_none().pb(8)
      .child(h_flex().flex_none().h(44).pl(13).pr(10).gap(4).items_center()
        // The red, yellow and green buttons of macOS go here. They are hidden with this panel.
        .child(SystemTrafficLightButtons.new())
        .child(this.renderHideButton())
        .child(div().flex_1())
        .child(h_flex().flex_none().gap(4).on_mouse_down("left", keepPress)
          .child(renderBackAndForwardButtons())
          .child(renderReloadButton())))
      .child(div().flex_none().px(10).child(this.addressField.render()));
  }

  /** While the panel only slid in because of the mouse, this makes it stay. */
  renderHideButton() {
    return div().flex_none().on_mouse_down("left", keepPress).child(
      IconButton.new("show-or-hide-panel", "panel-left").small().tooltip("Show or hide this panel")
        .on_click((event, cx) =>
          this.change(cx, () => runAction("vertical-tabs.showOrHidePanel"))));
  }

  renderBottomBar(canArrange) {
    // A new folder is pinned, as in Arc. Its menu can unpin it.
    return h_flex().flex_none().items_center().h(44).px(10)
      .when(canArrange, (bar) => bar.child(div().flex_none().on_mouse_down("left", keepPress).child(
        IconButton.new("new-folder", "folder-plus").small().tooltip("New folder")
          .on_click((event, cx) => this.createFolder(cx)))))
      .child(div().flex_1())
      .child(div().flex_none().on_mouse_down("left", keepPress).child(renderDownloadsButton()));
  }

  /** The tab on screen stays in the list when its folder is closed. */
  isVisible(item, shownId) {
    return !this.closedFolders.has(item.folder) || item.id === shownId;
  }

  renderFavorites(favorites, shownId) {
    const rows = [];
    for (let start = 0; start < favorites.length; start += FAVORITES_IN_A_ROW) {
      const tiles = favorites.slice(start, start + FAVORITES_IN_A_ROW).map((item) =>
        this.renderPlace(item, true, this.renderFavorite(item, item.id === shownId)));
      // So that a tile is as wide in a row that isn't full.
      while (tiles.length < FAVORITES_IN_A_ROW) {
        tiles.push(div().id(`no-favorite-${tiles.length}`).flex_1().min_w_0().h(48)
          .on_mouse_move((event, cx) => this.aimAfterFavorites(favorites, cx)));
      }
      rows.push(h_flex().gap(GAP_BETWEEN_FAVORITES).children(tiles));
    }
    return v_flex().flex_none().gap(8).pb(14).children(rows);
  }

  /** Where an item is, with the line that shows where something would go. */
  renderPlace(item, canArrange, content) {
    const part = this.target?.id === item.id ? this.target.part : null;
    // A new line for each, because every call changes the same one.
    // Tiles are beside each other, with more room between them than rows have.
    const isTile = item.section === "favorites";
    const renderBefore = () => isTile
      ? this.renderLine().w(2).top(4).bottom(4).left(-5)
      : this.renderLine().h(2).left(0).right(0).top(-1);
    const renderAfter = () => isTile
      ? this.renderLine().w(2).top(4).bottom(4).right(-5)
      : this.renderLine().h(2).left(0).right(0).bottom(-1);
    return div().id(`place-${item.id}`).relative()
      .when(isTile, (place) => place.flex_1().min_w_0())
      // 5 between rows, as in Arc.
      .when(!isTile, (place) => place.flex_none().pt(SPACE_ABOVE_ROW).pb(SPACE_BELOW_ROW))
      .when(item.folder !== null && item.type === "tab", (place) => place.pl(FOLDER_INDENT))
      .when(this.held === item.id && this.isDragging, (place) => place.opacity(0.35))
      .when(!canArrange, (place) => place.on_mouse_down("left", keepPress))
      .when(canArrange, (place) => place
        .on_mouse_down("left", ({ local_position, click_count }, cx) => {
          keepPress(null, cx);
          // Its name may be a text field now.
          if (this.renamed === item.id) return;
          // A double-click renames it, and holds nothing.
          if (click_count === 2 && this.canRename(item)) return this.startRenamingOnDoubleClick(item, cx);
          this.held = item.id;
          this.start = null;
          this.grabbedAt = local_position?.x ?? 0;
        })
        .on_mouse_move((event, cx) => this.aimAt(item, event, cx)))
      // Only if the button also goes up on the same tab, so you can still change your mind.
      .when(item.type === "tab" && item.isOpen, (place) => place
        .on_mouse_down("middle", () => {
          this.middlePressed = item.id;
        })
        .on_mouse_up("middle", () => {
          const isSameTab = this.middlePressed === item.id;
          this.middlePressed = null;
          if (isSameTab) closeTabInVerticalTabs(item, (cx, act) => act());
        }))
      .on_mouse_down("right", (event, cx) => this.letGo(cx))
      .child(this.renderWithMenu(item, canArrange, this.renderContent(item, part, content)))
      .when(this.contextMenu.isOpenFor(item.id), (place) =>
        place.child(this.renderMenuMark(item)))
      .when(part === "before", (place) => place.child(renderBefore()))
      .when(part === "after", (place) => place.child(renderAfter()));
  }

  renderContent(item, part, content) {
    const theme = getTheme();
    if (part === "inside") return content.bg(theme.accent);
    // A soft tint of the focus colour, while the item's menu is open. Its ring is drawn over it.
    if (this.contextMenu.isOpenFor(item.id)) return content.bg(mix(theme.ring, theme.background, 0.1));
    return content;
  }

  /** A thin ring around the item whose menu is open, so you can see which one it is about. */
  renderMenuMark(item) {
    const theme = getTheme();
    const isTile = item.section === "favorites";
    return div().absolute().top(isTile ? 0 : SPACE_ABOVE_ROW).bottom(isTile ? 0 : SPACE_BELOW_ROW).right(0)
      .left(item.folder !== null && item.type === "tab" ? FOLDER_INDENT : 0)
      .rounded(isTile ? 12 : ROW_ROUNDING)
      .border(1.5).border_color(mix(theme.ring, theme.background, 0.75));
  }

  /** The menu is in the middle of the panel, also for a small tile at the right. */
  renderWithMenu(item, canArrange, content) {
    if (this.renamed === item.id) return content;
    const width = this.measureMenu();
    const left = (this.width - width) / 2 - this.findDistanceFromLeft(item);
    return renderWithRightClickMenu(this.contextMenu, item.id, content, () =>
      item.type === "folder" ? this.listFolderChoices(item) : this.listTabChoices(item, canArrange),
    { width, left });
  }

  measureMenu() {
    return Math.min(this.width - 2 * MARGIN, WIDEST_MENU);
  }

  /** How far an item is from the left of the panel. */
  findDistanceFromLeft(item) {
    if (item.section === "favorites") {
      const favorites = this.items.filter(({ section }) => section === "favorites");
      const column = favorites.findIndex(({ id }) => id === item.id) % FAVORITES_IN_A_ROW;
      return MARGIN + column * (this.measureFavorite() + GAP_BETWEEN_FAVORITES);
    }
    return MARGIN + (item.folder !== null && item.type === "tab" ? FOLDER_INDENT : 0);
  }

  /** @returns {{ label: string, icon: string, onChoose: (cx: any) => void }[]} */
  listFolderChoices(folder) {
    return [
      { label: "Rename", icon: "pencil", onChoose: () => this.startRenaming(folder) },
      ...listChoicesForFolderInVerticalTabs(folder, { change: (cx, act) => this.change(cx, act) }),
    ];
  }

  /** @returns {{ label: string, icon: string, onChoose: (cx: any) => void }[]} */
  listTabChoices(row, canArrange) {
    const choices = listChoicesForTabInVerticalTabs(row, {
      all: this.items, canArrange, change: (cx, act) => this.change(cx, act),
    });
    if (!canArrange || !this.canRename(row)) return choices;
    return [{ label: "Rename", icon: "pencil", onChoose: () => this.startRenaming(row) }, ...choices];
  }

  /** Clicked while it is on screen, after it has left its pinned page, it goes back there. */
  renderFavorite(item, isShown) {
    const theme = getTheme();
    const canGoBack = isShown && item.hasLeftPinnedPage;
    const hasNoPage = !item.isOpen || item.live === "unloaded";
    return h_flex().id(item.id).h(48).justify_center().rounded(12)
      .tooltip(canGoBack ? `${item.title}. Click to go back to ${item.pinnedPage.title || item.pinnedPage.url}` : item.title)
      .bg(isShown ? theme.background : theme.accent)
      .when(isShown, (tile) => tile.shadow_sm())
      .hover((tile) => tile.bg(theme.background))
      .when(hasNoPage, (tile) => tile.opacity(OPACITY_OF_TAB_WITHOUT_PAGE))
      .child(SiteIcon.new(item.url))
      .on_click((event, cx) => {
        if (!canGoBack) return showTabInVerticalTabs(item, (cx, act) => this.change(cx, act), cx);
        this.change(cx, () => runAction("tab-organizer.goBackToPinnedPage", { id: item.id }));
      });
  }

  renderFolder({ id, name }) {
    return ListRow.new(id).label(name)
      .icon(this.closedFolders.has(id) ? "folder" : "folder-open")
      .end_on_hover(IconButton.new(`remove-${id}`, "x").small()
        .tooltip("Remove the folder, but keep its tabs")
        .on_click((event, cx) => this.change(cx, () => runAction("tab-organizer.removeFolder", { id }))))
      .on_click((event, cx) => {
        if (!this.closedFolders.delete(id)) this.closedFolders.add(id);
        cx.notify();
      });
  }

  /**
   * In place of the name of a tab or folder. Enter or a click elsewhere keeps what you typed, and
   * Escape doesn't.
   */
  renderNameField(item) {
    return h_flex().id(`rename-${item.id}`).py(2).gap(8).items_center()
      .when(item.type === "tab", (field) => field.pl(10).child(SiteIcon.new(item.url)))
      .on_mouse_down_out((event, cx) => this.finishRenaming(cx))
      .on_key_down((event, cx) => {
        if (event.keystroke !== "escape") return;
        this.renamed = null;
        cx.notify();
      })
      .child(div().flex_1().min_w_0().child(TextField.new(this.nameField)));
  }

  /** Favorites are tiles, which have no room for a name. */
  canRename(item) {
    return item.type === "folder" || item.section !== "favorites";
  }

  createFolder(cx) {
    this.change(cx, () => createFolderInVerticalTabs("New folder"), (id) =>
      this.startRenaming({ type: "folder", id, name: "New folder" }));
  }

  /** The first click of the two opened or closed a folder, so this undoes that. */
  startRenamingOnDoubleClick(item, cx) {
    this.letGo(cx);
    if (item.type === "folder" && !this.closedFolders.delete(item.id)) this.closedFolders.add(item.id);
    this.startRenaming(item);
    cx.notify();
  }

  startRenaming(item) {
    this.renamed = item.id;
    this.renamedHadName = item.type === "folder" || item.name !== null;
    this.renamedTitle = item.type === "folder" ? item.name : item.title;
    this.nameField.set_value(this.renamedTitle);
    this.nameField.focus();
    this.nameField.select_all();
  }

  /** A tab whose title you didn't change keeps following its page. An empty name does too. */
  finishRenaming(cx) {
    const id = this.renamed;
    if (id === null) return;
    this.renamed = null;
    const name = this.nameField.value();
    const item = this.items.find((each) => each.id === id);
    if (item?.type === "folder") {
      this.change(cx, () => runAction("tab-organizer.renameFolder", { id, name }));
    } else if (item && (this.renamedHadName || name.trim() !== this.renamedTitle)) {
      this.change(cx, () => runAction("tab-organizer.renameTab", { id, name }));
    }
    cx.notify();
  }

  followMouse({ local_position, bounds }, cx) {
    this.width = bounds.width;
    if (this.held === null) return;
    this.mouse = local_position;
    this.start ??= local_position;
    const distance = Math.hypot(local_position.x - this.start.x, local_position.y - this.start.y);
    if (distance >= PIXELS_BEFORE_DRAGGING) this.isDragging = true;
    if (this.isDragging) cx.notify();
  }

  /** Notes which part of an item the mouse is over while something is dragged. */
  aimAt(item, { local_position, bounds }, cx) {
    if (!this.isDragging || !local_position || !bounds) return;
    if (this.held === item.id) return this.aim(null, cx);
    // Favorites are side by side.
    const isTile = item.section === "favorites";
    const share = isTile ? local_position.x / bounds.width : local_position.y / bounds.height;
    const held = this.items.find(({ id }) => id === this.held);
    /** @type {"before" | "after" | "inside"} */
    let part = share < 0.5 ? "before" : "after";
    // Most of a folder's row means "in it", for tabs.
    if (item.type === "folder" && held?.type === "tab" && share > 0.25) part = "inside";
    this.aim({ id: item.id, part }, cx);
  }

  /** The empty places beside the favorites are behind the last one. */
  aimAfterFavorites(favorites, cx) {
    const others = favorites.filter(({ id }) => id !== this.held);
    const last = others[others.length - 1];
    this.aim(last ? { id: last.id, part: "after" } : null, cx);
  }

  /** @param {{ id: string, part: "before" | "after" | "inside" } | null} target Not if nothing can go there. */
  aim(target, cx) {
    if (!this.isDragging) return;
    const possible = planDropInVerticalTabs(this.items, this.held, target) ? target : null;
    if (possible?.id === this.target?.id && possible?.part === this.target?.part) return;
    this.target = possible;
    cx.notify();
  }

  letGo(cx) {
    const wasDragging = this.isDragging;
    this.held = null;
    this.isDragging = false;
    this.target = null;
    if (wasDragging) cx.notify();
  }

  drop(cx) {
    const { held, target, isDragging } = this;
    const plan = isDragging ? planDropInVerticalTabs(this.items, held, target) : null;
    this.letGo(cx);
    if (!plan) return;
    if (plan.folder !== null) this.closedFolders.delete(plan.folder);
    this.change(cx, () => runAction("tab-organizer.move", plan));
  }

  /** Runs an action, and shows why if that fails. */
  change(cx, act, whenDone = (_result) => {}) {
    cx.spawn(async (cx) => {
      try {
        whenDone(await act());
        this.problem = "";
      } catch (error) {
        this.problem = `Could not change your tabs: ${error.message}`;
      }
      cx.notify();
    });
  }
}
