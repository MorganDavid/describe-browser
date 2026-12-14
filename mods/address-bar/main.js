// The address of the page on screen. Click it to type another address, or words to
// search for. `tab-opener` decides what typed text means, and what a new tab shows.
// It also opens `downloads-list`, which can't do that itself while it is closed.

import { View, div } from "gpui-kit";
import { h_flex } from "gpui-base";
import { runAction } from "core/actions";
import { getRunningDownloads } from "core/downloads";
import { getShownTab, goBackInTab, goForwardInTab, reloadTab, showTab } from "core/tabs";
import { getTheme } from "core/theme";
import { IconButton, TextField, TextFieldState } from "core/ui";

export default class AddressBar extends View {
  /** What others can ask for, such as `shortcuts.json`. */
  actions = {
    focusAddressField: () => {
      this.field.focus();
      this.hasSelectedEverything = true;
      this.field.select_all();
    },
  };

  init() {
    this.problem = "";
    this.isTyping = false;
    this.hasSelectedEverything = false;
    /** What the field shows while nobody types in it. */
    this.address = "";
    /** The IDs of the downloads that the list was opened for. */
    this.knownDownloads = new Set(getRunningDownloads().map(({ id }) => id));
    this.field = TextFieldState.new("Search, or type an address");
    this.field.on("focus", (event, cx) => this.startTyping(cx));
    this.field.on("blur", (event, cx) => this.stopTyping(cx));
    this.field.on("submit", (event, cx) => this.openTypedText(cx));
  }

  render(cx) {
    const tab = getShownTab();
    const running = getRunningDownloads();
    this.openListForNewDownloads(running, cx);
    if (!this.isTyping) this.showAddress(tab?.url ?? "");
    return h_flex().size_full().px(8).gap(4)
      .child(this.renderButton("back", "arrow-left", "Back", tab, () => goBackInTab(tab.id)))
      .child(this.renderButton("forward", "arrow-right", "Forward", tab, () => goForwardInTab(tab.id)))
      .child(this.renderButton("reload", "rotate-cw", "Reload", tab, () => reloadTab(tab.id)))
      .child(div().id("address").flex_1().min_w_0()
        // Not as soon as the field has the keyboard, because the same click then puts the
        // cursor somewhere.
        .on_mouse_up("left", () => this.selectEverythingOnce())
        .on_key_down((event, cx) => {
          if (event.keystroke === "escape") this.giveKeyboardToPage(cx);
        })
        .child(TextField.new(this.field).h(28)))
      .child(this.renderButton("new-tab", "plus", "New tab", true, (cx) =>
        this.run(cx, () => runAction("tab-opener.openNewTab"))))
      .when(this.problem !== "", (bar) => bar.child(
        div().max_w(320).truncate().text_color(getTheme().destructive).child(this.problem)))
      .child(this.renderDownloadsButton(running.length));
  }

  /** With a dot while something is downloading. */
  renderDownloadsButton(count) {
    const tooltip = count === 0 ? "Downloads" : `Downloading ${count} ${count === 1 ? "file" : "files"}`;
    return div().relative().flex_none()
      .child(this.renderButton("downloads", "download", tooltip, true, (cx) =>
        this.run(cx, () => runAction("downloads-list.openFloatingPanel"))))
      .when(count > 0, (button) => button.child(
        div().absolute().top(3).right(3).size(8).rounded(4).bg(getTheme().primary)));
  }

  /** Once for each, so that the list stays closed if you close it. */
  openListForNewDownloads(running, cx) {
    const hasNewOne = running.some(({ id }) => !this.knownDownloads.has(id));
    this.knownDownloads = new Set(running.map(({ id }) => id));
    if (!hasNewOne) return;
    cx.spawn(async (cx) => {
      await cx.sleep(0); // Nothing can be opened while drawing.
      await runAction("downloads-list.openFloatingPanel");
    });
  }

  renderButton(id, icon, tooltip, isUsable, act) {
    return IconButton.new(id, icon).small().tooltip(tooltip).disabled(!isUsable)
      .on_click((event, cx) => act(cx));
  }

  showAddress(address) {
    if (this.address === address) return;
    this.address = address;
    this.field.set_value(address);
  }

  startTyping(cx) {
    this.isTyping = true;
    this.problem = "";
    cx.notify();
  }

  /** So that typing replaces the old address. The next click puts the cursor somewhere. */
  selectEverythingOnce() {
    if (this.hasSelectedEverything) return;
    this.hasSelectedEverything = true;
    this.field.select_all();
  }

  stopTyping(cx) {
    this.isTyping = false;
    this.hasSelectedEverything = false;
    // Whatever was typed but not opened goes away.
    this.address = null;
    cx.notify();
  }

  giveKeyboardToPage(cx) {
    this.stopTyping(cx);
    const tab = getShownTab();
    if (tab) showTab(tab.id);
  }

  openTypedText(cx) {
    const text = this.field.value();
    const tabId = getShownTab()?.id ?? null;
    this.giveKeyboardToPage(cx);
    this.run(cx, () => runAction("tab-opener.openTypedText", { text, tabId }));
  }

  /** Runs an action, and shows why if that fails. */
  run(cx, act) {
    cx.spawn(async (cx) => {
      try {
        await act();
        this.problem = "";
      } catch (error) {
        this.problem = error.message;
      }
      cx.notify();
    });
  }
}
