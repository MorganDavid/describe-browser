// The list of open tabs. Click one to show it, drag it to move it, or right-click it for
// a menu. The data mod `tab-organizer` remembers the order, folders and pins. Without it,
// this is a plain list. `history` remembers the tabs you closed.

import { View, div } from "gpui-kit";
import { Button, h_flex, Input, InputState, Popover, v_flex } from "gpui-base";
import { readFromDataMod, runDataModAction } from "core/data";
import { closeTab, getOpenTabs, getShownTab, openTab, reloadTab, showTab } from "core/tabs";

const HOVER_COLOR = "#e4e4e7";
const LINE_COLOR = "#2563eb";

export default class VerticalTabs extends View {
  init() {
    this.problem = "";
    /** The IDs of folders whose tabs are hidden. */
    this.closedFolders = new Set();
    /** What is held with the mouse, or `null`. */
    this.held = null;
    /** Where it would go: `{ row, part }`, with a part of that row. */
    this.target = null;
    /** The ID of the row whose menu is open, or `null`. */
    this.menuIsFor = null;
    this.renamed = null; // The ID of a folder.
    this.nameField = InputState.new({ placeholder: "Name of the folder" });
    this.nameField.on("submit", (event, cx) => this.finishRenaming(cx));
  }

  render(cx) {
    const { status, data } = readFromDataMod("tab-organizer", "items");
    const canArrange = status === "ready";
    const closedTabs = readFromDataMod("history", "closedTabs");
    this.items = this.joinWithOpenTabs(data ?? []);
    const shownId = getShownTab()?.id;
    const rows = this.items.filter((item) => this.isVisible(item, shownId));
    return v_flex().size_full()
      .child(v_flex().id("tabs").flex_1().min_h_0().overflow_y_scroll().p(8)
        .on_hover((isHovered, cx) => {
          if (!isHovered) this.letGo(cx);
        })
        .on_mouse_up("left", (event, cx) => this.drop(cx))
        .children(rows.map((item) =>
          this.renderPlace(item, canArrange, item.type === "folder"
            ? this.renderFolder(item)
            : this.renderTab(item, item.id === shownId, canArrange, cx)))))
      .when(this.problem !== "", (panel) => panel.child(div().flex_none().p(8).child(this.problem)))
      .child(h_flex().flex_none().m(8).gap(4)
        .when(canArrange, (bar) => bar.child(
          Button.new("new-folder").flex_none().px(8).py(4).rounded(6)
            .hover((button) => button.bg(HOVER_COLOR))
            .child("New folder")
            .on_click((event, cx) => this.createFolder(cx))))
        .child(div().flex_1())
        .when(closedTabs.status === "ready", (bar) => bar.child(
          this.renderReopenButton(closedTabs.data.length > 0))));
  }

  renderReopenButton(isAnyClosed) {
    return Button.new("reopen").flex_none().size(28).rounded(6).tooltip("Reopen closed tab")
      .disabled(!isAnyClosed)
      .when(!isAnyClosed, (button) => button.opacity(0.3))
      .when(isAnyClosed, (button) => button.hover((button) => button.bg(HOVER_COLOR)))
      .child("↺")
      .on_click((event, cx) =>
        this.change(cx, () => runDataModAction("history", "reopenLastClosedTab")));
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

  /** A row, with room for the line that shows where something would go. */
  renderPlace(item, canArrange, row) {
    const part = this.target?.row === item.id ? this.target.part : null;
    const line = (isHere) => div().flex_none().h(2).when(isHere, (line) => line.bg(LINE_COLOR));
    return v_flex().id(`place-${item.id}`).flex_none()
      .when(this.held === item.id && this.target !== null, (place) => place.opacity(0.5))
      .when(canArrange, (place) => place
        .on_mouse_down("left", () => {
          this.held = item.id;
        })
        .on_mouse_move((event, cx) => this.aimAt(item, event, cx)))
      .child(line(part === "before"))
      .child(this.renderWithMenu(item, canArrange,
        row.when(part === "inside", (row) => row.bg(HOVER_COLOR))))
      .child(line(part === "after"));
  }

  /** A row that opens a menu when you right-click it. */
  renderWithMenu(item, canArrange, row) {
    if (this.renamed === item.id) return row;
    const isOpen = this.menuIsFor === item.id;
    return Popover.new(`menu-${item.id}`).mouse_button("right").anchor("top_left")
      .trigger(row)
      .open(isOpen)
      .on_open_change((isOpen, cx) => {
        this.letGo(cx);
        this.menuIsFor = isOpen ? item.id : null;
        cx.notify();
      })
      .when(isOpen, (menu) => menu.content(this.renderMenu(item, canArrange)));
  }

  renderMenu(item, canArrange) {
    const choices = item.type === "folder" ? this.listFolderChoices(item) : this.listTabChoices(item, canArrange);
    return v_flex().id("menu").min_w(180).p(4).rounded(8).bg("#ffffff")
      .border_1().border_color("#d4d4d8").shadow_lg()
      .children(choices.map(([label, act]) =>
        Button.new(label).justify_start().px(8).py(4).rounded(4)
          .hover((button) => button.bg(HOVER_COLOR))
          .child(label)
          .on_click((event, cx) => {
            this.menuIsFor = null;
            act(cx);
            cx.notify();
          })));
  }

  /** @returns {[string, (cx: any) => void][]} */
  listTabChoices({ id, tab, pinned }, canArrange) {
    const others = this.items.filter((item) => item.type === "tab" && item.id !== id && !item.pinned);
    /** @type {[string, (cx: any) => void][]} */
    const choices = [
      ["Reload", () => reloadTab(id)],
      ["Duplicate", () => openTab(tab.url, { openerId: id })],
    ];
    if (canArrange) {
      choices.push([pinned ? "Unpin" : "Pin", (cx) =>
        this.arrange(cx, "setPinned", { tabId: id, on: !pinned })]);
    }
    choices.push(["Close", () => closeTab(id)]);
    if (others.length > 0) {
      choices.push(["Close the others, except pinned ones", () =>
        others.forEach((other) => closeTab(other.id))]);
    }
    return choices;
  }

  /** @returns {[string, (cx: any) => void][]} */
  listFolderChoices({ id, name }) {
    return [
      ["Rename", () => this.startRenaming(id, name)],
      ["Remove, but keep its tabs", (cx) => this.arrange(cx, "removeFolder", { id })],
    ];
  }

  renderTab({ id, tab, folder, pinned }, isShown, canArrange, cx) {
    const name = tab.title || tab.url;
    return h_flex().id(id).group(id).gap(4).pl(folder ? 28 : 8).pr(4).py(2).rounded(6)
      .hover((row) => row.bg(HOVER_COLOR))
      .when(isShown, (row) => row.font_bold())
      .child(div().flex_1().min_w_0().truncate()
        .child(tab.live === "loading" ? `${name} …` : name))
      .when(canArrange, (row) => row.child(
        Button.new(`pin-${id}`).flex_none().size(20).rounded(4)
          .tooltip(pinned ? "Unpin" : "Pin")
          .when(!pinned, (button) => button.opacity(0).group_hover(id, (button) => button.opacity(0.6)))
          .child("📌")
          .on_click((event, cx) => {
            this.ignoreRow(cx);
            this.arrange(cx, "setPinned", { tabId: id, on: !pinned });
          })))
      .child(Button.new(`close-${id}`).flex_none().size(20).rounded(4).tooltip("Close")
        .opacity(0).group_hover(id, (button) => button.opacity(0.6))
        .child("×")
        .on_click((event, cx) => {
          this.ignoreRow(cx);
          closeTab(id);
        }))
      .on_click(() => showTab(id));
  }

  renderFolder({ id, name }) {
    if (this.renamed === id) {
      return div().id(`rename-${id}`).px(4).py(2)
        .on_mouse_down_out((event, cx) => this.finishRenaming(cx))
        .on_key_down((event, cx) => {
          if (event.keystroke !== "escape") return;
          this.renamed = null;
          cx.notify();
        })
        .child(Input.new(this.nameField).h(24).px(6));
    }
    return h_flex().id(id).group(id).gap(4).px(8).pr(4).py(2).rounded(6)
      .hover((row) => row.bg(HOVER_COLOR))
      .child(div().flex_none().w(12).child(this.closedFolders.has(id) ? "▸" : "▾"))
      .child(div().flex_1().min_w_0().truncate().child(name))
      .child(this.renderFolderButton(id, "rename", "✎", "Rename", () => this.startRenaming(id, name)))
      .child(this.renderFolderButton(id, "remove", "×", "Remove the folder, but keep its tabs", (cx) =>
        this.arrange(cx, "removeFolder", { id })))
      .on_click((event, cx) => {
        if (!this.closedFolders.delete(id)) this.closedFolders.add(id);
        cx.notify();
      });
  }

  renderFolderButton(id, action, label, tooltip, act) {
    return Button.new(`${action}-${id}`).flex_none().size(20).rounded(4).tooltip(tooltip)
      .opacity(0).group_hover(id, (button) => button.opacity(0.6))
      .child(label)
      .on_click((event, cx) => {
        this.ignoreRow(cx);
        act(cx);
        cx.notify();
      });
  }

  /** For a button in a row, so that the click isn't for the row too. */
  ignoreRow(cx) {
    cx.stop_propagation();
    this.held = null;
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

  /** Notes which part of a row the mouse is over while something is held. */
  aimAt(item, { local_position, bounds }, cx) {
    if (this.held === null || !local_position || !bounds) return;
    const depth = local_position.y / bounds.height;
    const held = this.items.find(({ id }) => id === this.held);
    let part = depth < 0.5 ? "before" : "after";
    // Most of a folder's row means "in it", for tabs.
    if (item.type === "folder" && held?.type === "tab" && depth > 0.25) part = "inside";
    if (this.held === item.id) part = null;
    const target = part && { row: item.id, part };
    if (target?.row === this.target?.row && target?.part === this.target?.part) return;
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
    const row = this.items.find(({ id }) => id === target?.row);
    if (held === null || !row) return;
    if (target.part === "inside") {
      this.closedFolders.delete(row.id);
      return this.arrange(cx, "move", { id: held, folder: row.id });
    }
    // A folder can't go in another, so it goes beside that one.
    const isFolder = this.items.some(({ id, type }) => id === held && type === "folder");
    const folder = isFolder ? null : row.folder ?? null;
    const anchor = isFolder && row.folder ? row.folder : row.id;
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
