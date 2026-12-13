// The address of the page on screen. Click it to type another address, or words to
// search for. `tab-opener` decides what typed text means, and what a new tab shows.

import { View, div } from "gpui-kit";
import { Button, h_flex, Input, InputState } from "gpui-base";
import { runDataModAction } from "core/data";
import { getShownTab, goBackInTab, goForwardInTab, reloadTab, showTab } from "core/tabs";

const HOVER_COLOR = "#e4e4e7";

export default class AddressBar extends View {
  init() {
    this.problem = "";
    this.isTyping = false;
    this.hasSelectedEverything = false;
    /** What the field shows while nobody types in it. */
    this.address = "";
    this.field = InputState.new({ placeholder: "Search, or type an address" });
    this.field.on("focus", (event, cx) => this.startTyping(cx));
    this.field.on("blur", (event, cx) => this.stopTyping(cx));
    this.field.on("submit", (event, cx) => this.openTypedText(cx));
  }

  render() {
    const tab = getShownTab();
    if (!this.isTyping) this.showAddress(tab?.url ?? "");
    return h_flex().size_full().px(8).gap(4).bg("#fafafa")
      .child(this.renderButton("back", "‹", "Back", tab, () => goBackInTab(tab.id)))
      .child(this.renderButton("forward", "›", "Forward", tab, () => goForwardInTab(tab.id)))
      .child(this.renderButton("reload", "⟳", "Reload", tab, () => reloadTab(tab.id)))
      .child(div().id("address").flex_1().min_w_0()
        // Not as soon as the field has the keyboard, because the same click then puts the
        // cursor somewhere.
        .on_mouse_up("left", () => this.selectEverythingOnce())
        .on_key_down((event, cx) => {
          if (event.keystroke === "escape") this.giveKeyboardToPage(cx);
        })
        .child(Input.new(this.field).h(28).px(10).rounded(6)
          .bg("#ffffff").border_1().border_color("#d4d4d8")))
      .child(this.renderButton("new-tab", "+", "New tab", true, (cx) =>
        this.runAction(cx, "openNewTab", {})))
      .when(this.problem !== "", (bar) => bar.child(
        div().max_w(320).truncate().text_color("#b91c1c").child(this.problem)));
  }

  renderButton(id, label, tooltip, isUsable, act) {
    return Button.new(id).flex_none().size(28).rounded(6).text_lg().tooltip(tooltip)
      .disabled(!isUsable)
      .when(!isUsable, (button) => button.opacity(0.3))
      .when(isUsable, (button) => button.hover((button) => button.bg(HOVER_COLOR)))
      .child(label)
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
    this.field.set_selected_range({ start: 0, end: this.field.value().length });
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
    this.runAction(cx, "openTypedText", { text, tabId });
  }

  runAction(cx, action, options) {
    cx.spawn(async (cx) => {
      try {
        await runDataModAction("tab-opener", action, options);
        this.problem = "";
      } catch (error) {
        this.problem = error.message;
      }
      cx.notify();
    });
  }
}
