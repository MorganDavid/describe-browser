import { div } from "gpui-kit";
import { h_flex } from "gpui-base";
import { runAction } from "core/actions";
import { getShownTab, getTabInFront, putTabInFront, showTab } from "core/tabs";
import { getTheme } from "core/theme";
import { TextField, TextFieldState } from "core/ui";

/**
 * The address of the tab in front: usually the one on screen. Click it to type another address, or words to search for.
 * The data mod `tab-opener` decides what typed text means.
 *
 * It remembers things, so make one in `init()` and keep it:
 * `this.addressField = new AddressField()`. Then draw it with `this.addressField.render()`. It
 * fills the room that is left in a row. `renderConnectionProblem` goes before it.
 */
export class AddressField {
  constructor() {
    /** Why the typed text couldn't be opened. */
    this.problem = "";
    this.isTyping = false;
    this.hasSelectedEverything = false;
    /** What the field shows while nobody types in it. */
    this.address = "";
    this.field = TextFieldState.new("Search, or type an address");
    this.field.on("focus", (event, cx) => this.startTyping(cx));
    this.field.on("blur", (event, cx) => this.stopTyping(cx));
    this.field.on("submit", (event, cx) => this.openTypedText(cx));
  }

  /** Gives it the keyboard, so that typing replaces the address. */
  focus() {
    this.field.focus();
    this.hasSelectedEverything = true;
    this.field.select_all();
  }

  render() {
    if (!this.isTyping) this.showAddress(getTabInFront()?.url ?? "");
    return h_flex().flex_1().min_w_0().gap(4)
      .child(div().id("address").flex_1().min_w_0()
        // Not as soon as the field has the keyboard, because the same click then puts the
        // cursor somewhere.
        .on_mouse_up("left", () => this.selectEverythingOnce())
        .on_key_down((event, cx) => {
          if (event.keystroke === "escape") this.giveKeyboardToPage(cx);
        })
        .child(TextField.new(this.field).h(28)))
      .when(this.problem !== "", (row) => row.child(
        div().max_w(320).truncate().text_color(getTheme().destructive).child(this.problem)));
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
    const tab = getTabInFront();
    // One that a mod draws over the shown tab, or beside it, stays where it is.
    if (tab && tab.id !== getShownTab()?.id) putTabInFront(tab.id);
    else if (tab) showTab(tab.id);
  }

  openTypedText(cx) {
    const text = this.field.value();
    const tabId = getTabInFront()?.id ?? null;
    this.giveKeyboardToPage(cx);
    cx.spawn(async (cx) => {
      try {
        await runAction("tab-opener.openTypedText", { text, tabId });
        this.problem = "";
      } catch (error) {
        this.problem = error.message;
      }
      cx.notify();
    });
  }
}
