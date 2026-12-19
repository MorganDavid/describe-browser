// The list of open tabs. Click one to show it, middle-click it to close it, drag it to move
// it, or right-click it for a menu. The data mod `tab-organizer` remembers the order, folders
// and pins. Without it, this is a plain list. Above it is what the address bar had: the address,
// and the buttons to go back and forward and to reload. Beside the buttons of the window is one
// that hides this panel. The downloads are at the bottom.

import { View, div, svg } from "gpui-kit";
import { h_flex, v_flex } from "gpui-base";
import { runAction } from "core/actions";
import {
  ContextMenu,
  renderBackAndForwardButtons,
  renderDownloadsButton,
  renderReloadButton,
  renderWindowDragArea,
  renderWithRightClickMenu,
} from "core/component-library";
import { readFromDataMod } from "core/data";
import { getPanelPosition } from "core/panel";
import { closeTab, getOpenTabs, getShownTab, openTab, reloadTab, showTab } from "core/tabs";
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
import { END, isAmongPins, PIN_ZONE, planDrop } from "./dropping.js";

/** A tab whose page was unloaded to save memory. It comes back when the tab is shown. */
const OPACITY_OF_UNLOADED_TAB = 0.55;
const PINNED_TABS_IN_A_ROW = 3;
/** How far the mouse must go, so that a click with an unsteady hand moves nothing. */
const PIXELS_BEFORE_DRAGGING = 5;
const MARGIN = 10;
const GAP_BETWEEN_PINS = 8;
const FOLDER_INDENT = 16;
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
    /** Where it would go. @type {import("./dropping.js").Target | null} */
    this.target = null;
    this.contextMenu = new ContextMenu();
    this.renamed = null; // The ID of a folder.
    this.nameField = TextFieldState.new("Name of the folder");
    this.nameField.on("submit", (event, cx) => this.finishRenaming(cx));
  }

  render() {
    const { status, data } = readFromDataMod("tab-organizer", "items");
    const canArrange = status === "ready";
    this.items = this.joinWithOpenTabs(data ?? []);
    const shownId = getShownTab()?.id;
    const pinned = this.items.filter((item) => item.pinned);
    const others = this.items.filter((item) => !item.pinned && this.isVisible(item, shownId));
    const held = this.isDragging ? this.items.find(({ id }) => id === this.held) : undefined;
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
          .when(pinned.length > 0, (list) => list.child(this.renderPinnedTabs(pinned, shownId)))
          .when(pinned.length === 0 && held?.type === "tab", (list) => list.child(this.renderPinZone()))
          .children(others.map((item) =>
            this.renderPlace(item, canArrange, item.type === "folder"
              ? this.renderFolder(item)
              : this.renderTab(item, item.id === shownId))))
          .child(div().id("place-new-tab").relative().on_mouse_down("left", keepPress)
            .on_mouse_move((event, cx) => this.aim({ id: END, part: "before" }, cx))
            .child(ListRow.new("new-tab").icon("plus").label("New tab")
              .on_click((event, cx) =>
                this.change(cx, () => runAction("search-box.openFloatingPanel"))))
            .when(this.target?.id === END, (place) => place.child(this.renderLine().h(2).left(0).right(0).top(-1)))))
        // Its height is what is left, because it would be as high as the list otherwise.
        .child(div().id("below").flex_1().h(0)
          .on_mouse_move((event, cx) => this.aim({ id: END, part: "before" }, cx))))
      .when(this.problem !== "", (panel) => panel.child(
        div().flex_none().px(12).py(8).text_color(getTheme().destructive).child(this.problem)))
      .child(this.renderBottomBar(canArrange))
      .children(renderLinesTowardWhatIsBeside())
      .when(held !== undefined, (panel) => panel.child(this.renderHeld(held)));
  }

  /** A copy of what is held, under the mouse. Among the pins, it looks like one. */
  renderHeld(held) {
    const theme = getTheme();
    const icon = held.type === "folder"
      ? svg("icons/folder.svg").flex_none().size(16).text_color(theme.muted_foreground)
      : SiteIcon.new(held.tab.url);
    const box = h_flex().absolute().items_center().rounded(12).bg(theme.background)
      .border_1().border_color(theme.border).shadow_lg().opacity(0.95);
    const isPin = held.type === "tab"
      && (isAmongPins(this.items, this.target) || (held.pinned && this.target === null));
    if (isPin) {
      const width = this.measurePin();
      return box.w(width).h(48).left(this.mouse.x - width / 2).top(this.mouse.y - 24).justify_center()
        .child(icon);
    }
    const title = held.type === "folder" ? held.name : held.tab.title || held.tab.url;
    return box.w(this.width - 2 * MARGIN).h(36).px(10).gap(10)
      .left(this.mouse.x - this.grabbedAt).top(this.mouse.y - 18)
      .child(icon)
      .child(div().flex_1().min_w_0().truncate().child(title));
  }

  measurePin() {
    const gaps = GAP_BETWEEN_PINS * (PINNED_TABS_IN_A_ROW - 1);
    return (this.width - 2 * MARGIN - gaps) / PINNED_TABS_IN_A_ROW;
  }

  /** Shows where something would go. */
  renderLine() {
    return div().absolute().rounded(1).bg(getTheme().ring);
  }

  /** Where the first pin goes. It is only there while you drag a tab. */
  renderPinZone() {
    const theme = getTheme();
    const isAimedAt = this.target?.id === PIN_ZONE;
    return h_flex().id(PIN_ZONE).flex_none().h(48).mb(14).gap(8).items_center().justify_center().rounded(12)
      .border_1().border_dashed().border_color(isAimedAt ? theme.ring : theme.input)
      .when(isAimedAt, (zone) => zone.bg(theme.accent))
      .text_size(12).text_color(theme.muted_foreground)
      .on_mouse_move((event, cx) => this.aim({ id: PIN_ZONE, part: "inside" }, cx))
      .child(svg("icons/pin.svg").size(14).text_color(theme.muted_foreground))
      .child("Drop here to pin");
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
    return h_flex().flex_none().items_center().h(44).px(10)
      .when(canArrange, (bar) => bar.child(div().flex_none().on_mouse_down("left", keepPress).child(
        IconButton.new("new-folder", "folder-plus").small().tooltip("New folder")
          .on_click((event, cx) => this.createFolder(cx)))))
      .child(div().flex_1())
      .child(div().flex_none().on_mouse_down("left", keepPress).child(renderDownloadsButton()));
  }

  /**
   * Titles come from the browser, and the arrangement from `tab-organizer`. A tab that
   * just opened or closed may not be in both yet.
   */
  joinWithOpenTabs(items) {
    const openTabs = new Map(getOpenTabs().map((tab) => [tab.id, tab]));
    const joined = [];
    for (const item of items) {
      if (item.type === "folder") joined.push(item);
      const tab = openTabs.get(item.id);
      if (tab) joined.push({ ...item, tab });
      openTabs.delete(item.id);
    }
    for (const tab of openTabs.values()) {
      joined.push({ type: "tab", id: tab.id, folder: null, pinned: false, tab });
    }
    return joined;
  }

  /** The tab on screen stays in the list when its folder is closed. */
  isVisible(item, shownId) {
    return !this.closedFolders.has(item.folder) || item.id === shownId;
  }

  renderPinnedTabs(pinned, shownId) {
    const rows = [];
    for (let start = 0; start < pinned.length; start += PINNED_TABS_IN_A_ROW) {
      const tiles = pinned.slice(start, start + PINNED_TABS_IN_A_ROW).map((item) =>
        this.renderPlace(item, true, this.renderPinnedTab(item, item.id === shownId)));
      // So that a tile is as wide in a row that isn't full.
      while (tiles.length < PINNED_TABS_IN_A_ROW) {
        tiles.push(div().id(`no-pin-${tiles.length}`).flex_1().min_w_0().h(48)
          .on_mouse_move((event, cx) => this.aimAfterPins(pinned, cx)));
      }
      rows.push(h_flex().gap(GAP_BETWEEN_PINS).children(tiles));
    }
    return v_flex().flex_none().gap(8).pb(14).children(rows);
  }

  /** Where an item is, with the line that shows where something would go. */
  renderPlace(item, canArrange, content) {
    const part = this.target?.id === item.id ? this.target.part : null;
    // A new line for each, because every call changes the same one.
    // Tiles are beside each other, with more room between them than rows have.
    const renderBefore = () => item.pinned
      ? this.renderLine().w(2).top(4).bottom(4).left(-5)
      : this.renderLine().h(2).left(0).right(0).top(-1);
    const renderAfter = () => item.pinned
      ? this.renderLine().w(2).top(4).bottom(4).right(-5)
      : this.renderLine().h(2).left(0).right(0).bottom(-1);
    return div().id(`place-${item.id}`).relative()
      .when(item.pinned, (place) => place.flex_1().min_w_0())
      .when(!item.pinned, (place) => place.flex_none().py(1))
      .when(item.folder !== null && item.type === "tab", (place) => place.pl(FOLDER_INDENT))
      .when(this.held === item.id && this.isDragging, (place) => place.opacity(0.35))
      .when(!canArrange, (place) => place.on_mouse_down("left", keepPress))
      .when(canArrange, (place) => place
        .on_mouse_down("left", ({ local_position }, cx) => {
          keepPress(null, cx);
          // The folder's name may be a text field now.
          if (this.renamed === item.id) return;
          this.held = item.id;
          this.start = null;
          this.grabbedAt = local_position?.x ?? 0;
        })
        .on_mouse_move((event, cx) => this.aimAt(item, event, cx)))
      // Only if the button also goes up on the same tab, so you can still change your mind.
      .when(item.type === "tab", (place) => place
        .on_mouse_down("middle", () => {
          this.middlePressed = item.id;
        })
        .on_mouse_up("middle", () => {
          const isSameTab = this.middlePressed === item.id;
          this.middlePressed = null;
          if (isSameTab) closeTab(item.id);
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
    return div().absolute().top(item.pinned ? 0 : 1).bottom(item.pinned ? 0 : 1).right(0)
      .left(item.folder !== null && item.type === "tab" ? FOLDER_INDENT : 0)
      .rounded(item.pinned ? 12 : ROW_ROUNDING)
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
    if (item.pinned) {
      const pins = this.items.filter(({ pinned }) => pinned);
      const column = pins.findIndex(({ id }) => id === item.id) % PINNED_TABS_IN_A_ROW;
      return MARGIN + column * (this.measurePin() + GAP_BETWEEN_PINS);
    }
    return MARGIN + (item.folder !== null && item.type === "tab" ? FOLDER_INDENT : 0);
  }

  /** @returns {{ label: string, icon: string, onChoose: (cx: any) => void }[]} */
  listTabChoices({ id, tab, pinned }, canArrange) {
    const others = this.items.filter((item) => item.type === "tab" && item.id !== id && !item.pinned);
    const choices = [
      { label: "Reload", icon: "rotate-cw", onChoose: () => reloadTab(id) },
      { label: "Duplicate", icon: "copy", onChoose: () => openTab(tab.url, { openerId: id }) },
    ];
    if (canArrange) {
      choices.push({
        label: pinned ? "Unpin" : "Pin",
        icon: pinned ? "pin-off" : "pin",
        onChoose: (cx) => this.change(cx, () => runAction("tab-organizer.setPinned", { tabId: id, on: !pinned })),
      });
    }
    choices.push({ label: "Close", icon: "x", onChoose: () => closeTab(id) });
    if (others.length > 0) {
      choices.push({
        label: "Close others, keep pins",
        icon: "copy-x",
        onChoose: () => others.forEach((other) => closeTab(other.id)),
      });
    }
    return choices;
  }

  /** @returns {{ label: string, icon: string, onChoose: (cx: any) => void }[]} */
  listFolderChoices({ id, name }) {
    return [
      { label: "Rename", icon: "pencil", onChoose: () => this.startRenaming(id, name) },
      {
        label: "Remove, but keep its tabs",
        icon: "x",
        onChoose: (cx) => this.change(cx, () => runAction("tab-organizer.removeFolder", { id })),
      },
    ];
  }

  renderPinnedTab({ id, tab }, isShown) {
    const theme = getTheme();
    return h_flex().id(id).h(48).justify_center().rounded(12).tooltip(tab.title || tab.url)
      .bg(isShown ? theme.background : theme.accent)
      .when(isShown, (tile) => tile.shadow_sm())
      .hover((tile) => tile.bg(theme.background))
      .when(tab.live === "unloaded", (tile) => tile.opacity(OPACITY_OF_UNLOADED_TAB))
      .child(SiteIcon.new(tab.url))
      .on_click(() => showTab(id));
  }

  renderTab({ id, tab }, isShown) {
    const row = ListRow.new(id).start(SiteIcon.new(tab.url)).label(tab.title || tab.url)
      .selected(isShown)
      .end_on_hover(IconButton.new(`close-${id}`, "x").small().tooltip("Close")
        .on_click(() => closeTab(id)))
      .on_click(() => showTab(id));
    // Its page was unloaded to save memory, and comes back when it is shown.
    return tab.live === "unloaded" ? div().opacity(OPACITY_OF_UNLOADED_TAB).child(row) : row;
  }

  renderFolder({ id, name }) {
    if (this.renamed === id) {
      return div().id(`rename-${id}`).py(2)
        .on_mouse_down_out((event, cx) => this.finishRenaming(cx))
        .on_key_down((event, cx) => {
          if (event.keystroke !== "escape") return;
          this.renamed = null;
          cx.notify();
        })
        .child(TextField.new(this.nameField));
    }
    return ListRow.new(id).label(name)
      .icon(this.closedFolders.has(id) ? "folder" : "folder-open")
      .end_on_hover(h_flex()
        .child(IconButton.new(`rename-${id}`, "pencil").small().tooltip("Rename")
          .on_click((event, cx) => {
            this.startRenaming(id, name);
            cx.notify();
          }))
        .child(IconButton.new(`remove-${id}`, "x").small()
          .tooltip("Remove the folder, but keep its tabs")
          .on_click((event, cx) => this.change(cx, () => runAction("tab-organizer.removeFolder", { id })))))
      .on_click((event, cx) => {
        if (!this.closedFolders.delete(id)) this.closedFolders.add(id);
        cx.notify();
      });
  }

  createFolder(cx) {
    this.change(cx, () => runAction("tab-organizer.createFolder", { name: "New folder" }), (id) => this.startRenaming(id, "New folder"));
  }

  startRenaming(id, name) {
    this.renamed = id;
    this.nameField.set_value(name);
  }

  finishRenaming(cx) {
    const id = this.renamed;
    if (id === null) return;
    this.renamed = null;
    this.change(cx, () => runAction("tab-organizer.renameFolder", { id, name: this.nameField.value() }));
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
    // Pinned tabs are side by side.
    const share = item.pinned ? local_position.x / bounds.width : local_position.y / bounds.height;
    const held = this.items.find(({ id }) => id === this.held);
    /** @type {import("./dropping.js").Target["part"]} */
    let part = share < 0.5 ? "before" : "after";
    // Most of a folder's row means "in it", for tabs.
    if (item.type === "folder" && held?.type === "tab" && share > 0.25) part = "inside";
    this.aim({ id: item.id, part }, cx);
  }

  /** The empty places beside the pins are behind the last one. */
  aimAfterPins(pinned, cx) {
    const others = pinned.filter(({ id }) => id !== this.held);
    const last = others[others.length - 1];
    this.aim(last ? { id: last.id, part: "after" } : null, cx);
  }

  /** @param {import("./dropping.js").Target | null} target Not if nothing can go there. */
  aim(target, cx) {
    if (!this.isDragging) return;
    const possible = planDrop(this.items, this.held, target) ? target : null;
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
    const plan = isDragging ? planDrop(this.items, held, target) : null;
    this.letGo(cx);
    if (!plan) return;
    const { pin, after, folder } = plan;
    if (folder !== null) this.closedFolders.delete(folder);
    this.change(cx, async () => {
      if (pin !== null) await runAction("tab-organizer.setPinned", { tabId: held, on: pin });
      await runAction("tab-organizer.move", { id: held, after, folder });
    });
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
