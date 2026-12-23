// The list of open tabs. Click one to show it, drag it to move it, or right-click it for
// a menu. Double-click a tab or folder, or choose Rename in its menu, to give it a name. The data mod `tab-organizer` remembers the order, folders and pins. Without it,
// this is a plain list. Favorites are tiles. Pinned tabs are rows like any other, but keep their
// pinned page and stay when closed. The rows come from `tab-list-for-vertical-tabs.js` of the
// component library, which the Arc and vertical-tabs templates use for more. `history` remembers the tabs you closed, and `tab-opener` decides
// what a new one shows.

import { View, div } from "gpui-kit";
import { h_flex, v_flex } from "gpui-base";
import { runAction } from "core/actions";
import {
  ContextMenu,
  arrangeTabsForVerticalTabs,
  renderTabRowForVerticalTabs,
  renderWindowDragArea,
  showTabInVerticalTabs,
  renderWithRightClickMenu,
} from "core/component-library";
import { readFromDataMod } from "core/data";
import { getPanelPosition } from "core/panel";
import { closeTab, getShownTab, openTab, reloadTab } from "core/tabs";
import { getTheme } from "core/theme";
import {
  IconButton,
  ListRow,
  SiteIcon,
  SystemTrafficLightButtons,
  TextField,
  TextFieldState,
} from "core/ui";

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
    this.items = arrangeTabsForVerticalTabs(data).all
      .map((item) => ({
        ...item,
        folder: item.type === "tab" ? item.folder : null,
        favorite: item.section === "favorites",
      }));
    const shownId = getShownTab()?.id;
    const pinned = this.items.filter((item) => item.favorite);
    const others = this.items.filter((item) => !item.favorite && this.isVisible(item, shownId));
    return v_flex().relative().size_full()
      .child(this.renderTopRow())
      .child(v_flex().id("tabs").flex_1().min_h_0().overflow_y_scroll().px(10).pb(10)
        .on_hover((isHovered, cx) => {
          if (!isHovered) this.letGo(cx);
        })
        .on_mouse_up("left", (event, cx) => this.drop(cx))
        .when(pinned.length > 0, (list) => list.child(this.renderPinnedTabs(pinned, shownId)))
        .child(ListRow.new("new-tab").icon("plus").label("New tab")
          .on_click((event, cx) =>
            this.change(cx, () => runAction("tab-opener.openNewTab"))))
        .children(others.map((item) =>
          this.renderPlace(item, canArrange, this.renamed === item.id
            ? this.renderNameField(item)
            : item.type === "folder"
              ? this.renderFolder(item)
              : this.renderTab(item, item.id === shownId)))))
      .when(this.problem !== "", (panel) => panel.child(
        div().flex_none().px(12).py(8).text_color(getTheme().destructive).child(this.problem)))
      .child(this.renderBottomBar(canArrange))
      .children(renderLinesTowardWhatIsBeside());
  }

  /** With the red, yellow and green buttons of macOS. They are hidden with this panel. */
  renderTopRow() {
    return h_flex().flex_none().h(44).pl(13).items_center()
      .child(SystemTrafficLightButtons.new())
      .child(renderWindowDragArea());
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
            this.change(cx, () => runAction("history.reopenLastClosedTab")))));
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
    const before = item.favorite ? line.w(2).top(0).bottom(0).left(-5) : line.h(2).left(0).right(0).top(-1);
    const after = item.favorite ? line.w(2).top(0).bottom(0).right(-5) : line.h(2).left(0).right(0).bottom(-1);
    return div().id(`place-${item.id}`).relative()
      .when(item.favorite, (place) => place.flex_1().min_w_0())
      .when(!item.favorite, (place) => place.flex_none().py(1))
      .when(item.folder !== null && item.type === "tab", (place) => place.pl(16))
      .when(this.held === item.id && this.target !== null, (place) => place.opacity(0.5))
      .when(canArrange, (place) => place
        .on_mouse_down("left", ({ click_count }, cx) => {
          if (this.renamed === item.id) return;
          // A double-click renames it, and holds nothing.
          if (click_count === 2 && !item.favorite) return this.startRenamingOnDoubleClick(item, cx);
          this.held = item.id;
        })
        .on_mouse_move((event, cx) => this.aimAt(item, event, cx)))
      .on_mouse_down("right", (event, cx) => this.letGo(cx))
      .child(this.renderWithMenu(item, canArrange,
        part === "inside" ? content.bg(getTheme().accent) : content))
      .when(part === "before", (place) => place.child(before))
      .when(part === "after", (place) => place.child(after));
  }

  /** Something that opens a menu when you right-click it. */
  renderWithMenu(item, canArrange, content) {
    if (this.renamed === item.id) return content;
    return renderWithRightClickMenu(this.contextMenu, item.id, content, () =>
      item.type === "folder" ? this.listFolderChoices(item) : this.listTabChoices(item, canArrange));
  }

  /** @returns {{ label: string, icon: string, onChoose: (cx: any) => void }[]} */
  listTabChoices(row, canArrange) {
    const { id, url, section, isOpen, hasLeftPinnedPage } = row;
    const pinned = section !== "normal";
    const others = this.items.filter((item) => item.type === "tab" && item.id !== id && item.section === "normal");
    const choices = [
      { label: "Reload", icon: "rotate-cw", onChoose: () => reloadTab(id) },
      { label: "Duplicate", icon: "copy", onChoose: () => openTab(url, { openerId: id }) },
    ];
    if (canArrange) {
      choices.push({
        label: pinned ? "Unpin" : "Pin",
        icon: pinned ? "pin-off" : "pin",
        onChoose: (cx) => this.change(cx, () =>
          runAction("tab-organizer.setSection", { id, section: pinned ? "normal" : "favorites" })),
      });
    }
    choices.push({ label: "Close", icon: "x", onChoose: () => closeTab(id) });
    if (others.length > 0) {
      choices.push({
        label: "Close the others, except pinned ones",
        icon: "copy-x",
        onChoose: () => others.forEach((other) => closeTab(other.id)),
      });
    }
    // Last, so that the others keep their places.
    /** @param {() => Promise<unknown>} run */
    const act = (run) => (cx) => this.change(cx, run);
    if (canArrange && section !== "pinned") {
      choices.push({ label: "Move to Pinned", icon: "pin", onChoose: act(() => runAction("tab-organizer.setSection", { id, section: "pinned" })) });
    }
    if (canArrange && isOpen && hasLeftPinnedPage) {
      choices.push({ label: "Replace Pinned URL with Current", icon: "map-pin", onChoose: act(() => runAction("tab-organizer.replacePinnedPageWithCurrent", { id })) });
    }
    if (canArrange && !row.favorite) {
      choices.push({ label: "Rename", icon: "pencil", onChoose: () => this.startRenaming(row) });
    }
    return choices;
  }

  /** @returns {{ label: string, icon: string, onChoose: (cx: any) => void }[]} */
  listFolderChoices(folder) {
    const { id } = folder;
    return [
      { label: "Rename", icon: "pencil", onChoose: () => this.startRenaming(folder) },
      {
        label: "Remove, but keep its tabs",
        icon: "x",
        onChoose: (cx) => this.change(cx, () => runAction("tab-organizer.removeFolder", { id })),
      },
    ];
  }

  renderPinnedTab(item, isShown) {
    const { id, url, title } = item;
    const theme = getTheme();
    return h_flex().id(id).h(48).justify_center().rounded(12).tooltip(title)
      .bg(isShown ? theme.background : theme.accent)
      .when(isShown, (tile) => tile.shadow_sm())
      .hover((tile) => tile.bg(theme.background))
      .when(!item.isOpen, (tile) => tile.opacity(0.55))
      .child(SiteIcon.new(url))
      .on_click((event, cx) => showTabInVerticalTabs(item, (cx, act) => this.change(cx, act), cx));
  }

  renderTab(item, isShown) {
    return renderTabRowForVerticalTabs(item, { isShown, change: (cx, act) => this.change(cx, act) });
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

  renderFolder({ id, name }) {
    return ListRow.new(id).label(name)
      .icon(this.closedFolders.has(id) ? "chevron-right" : "chevron-down")
      .end_on_hover(IconButton.new(`remove-${id}`, "x").small()
        .tooltip("Remove the folder, but keep its tabs")
        .on_click((event, cx) => this.change(cx, () => runAction("tab-organizer.removeFolder", { id }))))
      .on_click((event, cx) => {
        if (!this.closedFolders.delete(id)) this.closedFolders.add(id);
        cx.notify();
      });
  }

  createFolder(cx) {
    this.change(cx, () => runAction("tab-organizer.createFolder", { name: "New folder" }), (id) =>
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

  /** Notes which part of an item the mouse is over while something is held. */
  aimAt(item, { local_position, bounds }, cx) {
    if (this.held === null || !local_position || !bounds) return;
    // Favorites are side by side.
    const share = item.favorite ? local_position.x / bounds.width : local_position.y / bounds.height;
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
      return this.change(cx, () => runAction("tab-organizer.move", { id: held, folder: neighbour.id }));
    }
    // A folder can't go in another, so it goes beside that one.
    const isFolder = this.items.some(({ id, type }) => id === held && type === "folder");
    const folder = isFolder ? null : neighbour.folder ?? null;
    const anchor = isFolder && neighbour.folder ? neighbour.folder : neighbour.id;
    const after = target.part === "after" ? anchor : this.findItemBefore(anchor, folder, held);
    this.change(cx, () => runAction("tab-organizer.move", { id: held, after, folder }));
  }

  /** The item that this one comes straight after, in the same folder, or `null`. */
  findItemBefore(id, folder, held) {
    const siblings = this.items.filter((item) => (item.folder ?? null) === folder && item.id !== held);
    return siblings[siblings.findIndex((item) => item.id === id) - 1]?.id ?? null;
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
 * A line on each edge beside the page or a row or column of several, in this panel's outermost
 * pixel. Not toward another panel, so that two beside each other don't draw two lines. The browser
 * draws none.
 */
function renderLinesTowardWhatIsBeside() {
  const position = getPanelPosition();
  if (position?.type !== "docked") return [];
  const needsLine = (beside) => beside === "pages" || beside === "several";
  const line = () => div().absolute().bg(getTheme().border);
  return [
    needsLine(position.left) && line().top(0).left(0).h_full().w(1),
    needsLine(position.right) && line().top(0).right(0).h_full().w(1),
    needsLine(position.top) && line().top(0).left(0).w_full().h(1),
    needsLine(position.bottom) && line().bottom(0).left(0).w_full().h(1),
  ].filter(Boolean);
}
