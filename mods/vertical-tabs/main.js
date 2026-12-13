// The list of open tabs. Click one to show it, drag it to move it, or right-click it for
// a menu. The data mod `tab-organizer` remembers the order, folders and pins. Without it,
// this is a plain list. `history` remembers the tabs you closed, and `tab-opener` decides
// what a new one shows.

import { View, div } from "gpui-kit";
import { h_flex, Popover, v_flex } from "gpui-base";
import { readFromDataMod, runDataModAction } from "core/data";
import { closeTab, getOpenTabs, getShownTab, openTab, reloadTab, showTab } from "core/tabs";
import { getTheme } from "core/theme";
import { IconButton, ListRow, TextField, TextFieldState } from "core/ui";

const PINNED_TABS_IN_A_ROW = 4;

export default class VerticalTabs extends View {
  init() {
    this.problem = "";
    /** The IDs of folders whose tabs are hidden. */
    this.closedFolders = new Set();
    /** What is held with the mouse, or `null`. */
    this.held = null;
    /** Where it would go: `{ id, part }`, with a part of that item. */
    this.target = null;
    /** The ID of the item whose menu is open, or `null`. */
    this.menuIsFor = null;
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
    return v_flex().size_full()
      .child(v_flex().id("tabs").flex_1().min_h_0().overflow_y_scroll().px(10).pt(12).pb(10)
        .on_hover((isHovered, cx) => {
          if (!isHovered) this.letGo(cx);
        })
        .on_mouse_up("left", (event, cx) => this.drop(cx))
        .when(pinned.length > 0, (list) => list.child(this.renderPinnedTabs(pinned, shownId)))
        .child(ListRow.new("new-tab").icon("plus").label("New tab")
          .on_click((event, cx) =>
            this.change(cx, () => runDataModAction("tab-opener", "openNewTab"))))
        .children(others.map((item) =>
          this.renderPlace(item, canArrange, item.type === "folder"
            ? this.renderFolder(item)
            : this.renderTab(item, item.id === shownId)))))
      .when(this.problem !== "", (panel) => panel.child(
        div().flex_none().px(12).py(8).text_color(getTheme().destructive).child(this.problem)))
      .child(this.renderBottomBar(canArrange));
  }

  renderBottomBar(canArrange) {
    const closedTabs = readFromDataMod("history", "closedTabs");
    return h_flex().flex_none().px(10).pb(10).gap(2)
      .when(canArrange, (bar) => bar.child(
        IconButton.new("new-folder", "folder-plus").tooltip("New folder")
          .on_click((event, cx) => this.createFolder(cx))))
      .child(div().flex_1())
      .when(closedTabs.status === "ready", (bar) => bar.child(
        IconButton.new("reopen", "undo-2").tooltip("Reopen closed tab")
          .disabled(closedTabs.data.length === 0)
          .on_click((event, cx) =>
            this.change(cx, () => runDataModAction("history", "reopenLastClosedTab")))));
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
      while (tiles.length < PINNED_TABS_IN_A_ROW) tiles.push(div().flex_1());
      rows.push(h_flex().gap(8).children(tiles));
    }
    return v_flex().flex_none().gap(8).children(rows)
      .child(div().h(1).mx(6).mt(4).mb(12).bg(getTheme().border));
  }

  /** Where an item is, with the line that shows where something would go. */
  renderPlace(item, canArrange, content) {
    const part = this.target?.id === item.id ? this.target.part : null;
    const line = div().absolute().bg(getTheme().ring);
    // Tiles are beside each other, with more room between them than rows have.
    const before = item.pinned ? line.w(2).top(0).bottom(0).left(-5) : line.h(2).left(0).right(0).top(-1);
    const after = item.pinned ? line.w(2).top(0).bottom(0).right(-5) : line.h(2).left(0).right(0).bottom(-1);
    return div().id(`place-${item.id}`).relative()
      .when(item.pinned, (place) => place.flex_1().min_w_0())
      .when(!item.pinned, (place) => place.flex_none().py(1))
      .when(item.folder !== null && item.type === "tab", (place) => place.pl(16))
      .when(this.held === item.id && this.target !== null, (place) => place.opacity(0.5))
      .when(canArrange, (place) => place
        .on_mouse_down("left", () => {
          this.held = item.id;
        })
        .on_mouse_move((event, cx) => this.aimAt(item, event, cx)))
      .child(this.renderWithMenu(item, canArrange,
        part === "inside" ? content.bg(getTheme().accent) : content))
      .when(part === "before", (place) => place.child(before))
      .when(part === "after", (place) => place.child(after));
  }

  /** Something that opens a menu when you right-click it. */
  renderWithMenu(item, canArrange, content) {
    if (this.renamed === item.id) return content;
    const isOpen = this.menuIsFor === item.id;
    return Popover.new(`menu-${item.id}`).mouse_button("right").anchor("top_left")
      .trigger(content)
      .open(isOpen)
      .on_open_change((isOpen, cx) => {
        this.letGo(cx);
        this.menuIsFor = isOpen ? item.id : null;
        cx.notify();
      })
      .when(isOpen, (menu) => menu.content(this.renderMenu(item, canArrange)));
  }

  renderMenu(item, canArrange) {
    const theme = getTheme();
    const choices = item.type === "folder" ? this.listFolderChoices(item) : this.listTabChoices(item, canArrange);
    return v_flex().id("menu").w(290).p(4).rounded(12).bg(theme.background)
      .border_1().border_color(theme.border).shadow_lg()
      .children(choices.map(({ label, icon, act }) =>
        ListRow.new(label).icon(icon).label(label)
          .on_click((event, cx) => {
            this.menuIsFor = null;
            act(cx);
            cx.notify();
          })));
  }

  /** @returns {{ label: string, icon: string, act: (cx: any) => void }[]} */
  listTabChoices({ id, tab, pinned }, canArrange) {
    const others = this.items.filter((item) => item.type === "tab" && item.id !== id && !item.pinned);
    const choices = [
      { label: "Reload", icon: "rotate-cw", act: () => reloadTab(id) },
      { label: "Duplicate", icon: "copy", act: () => openTab(tab.url, { openerId: id }) },
    ];
    if (canArrange) {
      choices.push({
        label: pinned ? "Unpin" : "Pin",
        icon: pinned ? "pin-off" : "pin",
        act: (cx) => this.arrange(cx, "setPinned", { tabId: id, on: !pinned }),
      });
    }
    choices.push({ label: "Close", icon: "x", act: () => closeTab(id) });
    if (others.length > 0) {
      choices.push({
        label: "Close the others, except pinned ones",
        icon: "copy-x",
        act: () => others.forEach((other) => closeTab(other.id)),
      });
    }
    return choices;
  }

  /** @returns {{ label: string, icon: string, act: (cx: any) => void }[]} */
  listFolderChoices({ id, name }) {
    return [
      { label: "Rename", icon: "pencil", act: () => this.startRenaming(id, name) },
      {
        label: "Remove, but keep its tabs",
        icon: "x",
        act: (cx) => this.arrange(cx, "removeFolder", { id }),
      },
    ];
  }

  renderPinnedTab({ id, tab }, isShown) {
    const theme = getTheme();
    return h_flex().id(id).h(48).justify_center().rounded(12).tooltip(tab.title || tab.url)
      .bg(isShown ? theme.background : theme.accent)
      .when(isShown, (tile) => tile.shadow_sm())
      .hover((tile) => tile.bg(theme.background))
      .child(renderWebsite(tab.url, 20))
      .on_click(() => showTab(id));
  }

  renderTab({ id, tab }, isShown) {
    return ListRow.new(id).start(renderWebsite(tab.url, 16)).label(tab.title || tab.url)
      .selected(isShown).loading(tab.live === "loading")
      .end_on_hover(IconButton.new(`close-${id}`, "x").small().tooltip("Close")
        .on_click(() => closeTab(id)))
      .on_click(() => showTab(id));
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
      .icon(this.closedFolders.has(id) ? "chevron-right" : "chevron-down")
      .end_on_hover(h_flex()
        .child(IconButton.new(`rename-${id}`, "pencil").small().tooltip("Rename")
          .on_click((event, cx) => {
            this.startRenaming(id, name);
            cx.notify();
          }))
        .child(IconButton.new(`remove-${id}`, "x").small()
          .tooltip("Remove the folder, but keep its tabs")
          .on_click((event, cx) => this.arrange(cx, "removeFolder", { id }))))
      .on_click((event, cx) => {
        if (!this.closedFolders.delete(id)) this.closedFolders.add(id);
        cx.notify();
      });
  }

  createFolder(cx) {
    this.arrange(cx, "createFolder", { name: "New folder" }, (id) => this.startRenaming(id, "New folder"));
  }

  startRenaming(id, name) {
    this.renamed = id;
    this.nameField.set_value(name);
  }

  finishRenaming(cx) {
    const id = this.renamed;
    if (id === null) return;
    this.renamed = null;
    this.arrange(cx, "renameFolder", { id, name: this.nameField.value() });
    cx.notify();
  }

  /** Notes which part of an item the mouse is over while something is held. */
  aimAt(item, { local_position, bounds }, cx) {
    if (this.held === null || !local_position || !bounds) return;
    // Pinned tabs are side by side.
    const share = item.pinned ? local_position.x / bounds.width : local_position.y / bounds.height;
    const held = this.items.find(({ id }) => id === this.held);
    let part = share < 0.5 ? "before" : "after";
    // Most of a folder's row means "in it", for tabs.
    if (item.type === "folder" && held?.type === "tab" && share > 0.25) part = "inside";
    if (this.held === item.id) part = null;
    const target = part && { id: item.id, part };
    if (target?.id === this.target?.id && target?.part === this.target?.part) return;
    this.target = target;
    cx.notify();
  }

  letGo(cx) {
    this.held = null;
    if (this.target === null) return;
    this.target = null;
    cx.notify();
  }

  drop(cx) {
    const { held, target } = this;
    this.letGo(cx);
    const neighbour = this.items.find(({ id }) => id === target?.id);
    if (held === null || !neighbour) return;
    if (target.part === "inside") {
      this.closedFolders.delete(neighbour.id);
      return this.arrange(cx, "move", { id: held, folder: neighbour.id });
    }
    // A folder can't go in another, so it goes beside that one.
    const isFolder = this.items.some(({ id, type }) => id === held && type === "folder");
    const folder = isFolder ? null : neighbour.folder ?? null;
    const anchor = isFolder && neighbour.folder ? neighbour.folder : neighbour.id;
    const after = target.part === "after" ? anchor : this.findItemBefore(anchor, folder, held);
    this.arrange(cx, "move", { id: held, after, folder });
  }

  /** The item that this one comes straight after, in the same folder, or `null`. */
  findItemBefore(id, folder, held) {
    const siblings = this.items.filter((item) => (item.folder ?? null) === folder && item.id !== held);
    return siblings[siblings.findIndex((item) => item.id === id) - 1]?.id ?? null;
  }

  /** Asks `tab-organizer` for a change. */
  arrange(cx, action, options, whenDone) {
    this.change(cx, () => runDataModAction("tab-organizer", action, options), whenDone);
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

/** The first letter of a website, until the browser has its real icon. */
function renderWebsite(url, size) {
  const theme = getTheme();
  const name = url.replace(/^[a-z]+:(\/\/)?(www\.)?/i, "");
  return h_flex().flex_none().size(size).justify_center().rounded(size * 0.3)
    .bg(theme.primary).text_color(theme.primary_foreground)
    .text_size(size * 0.6).font_semibold()
    .child((name[0] ?? "?").toUpperCase());
}
