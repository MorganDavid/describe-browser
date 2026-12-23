// A copy of `address-field.js` from the component library, for a narrow panel. It shows only the
// website until you click it, and then the whole address. It is about the tab in front: a glance,
// while one is open, or else the tab on screen.

import { div } from "gpui-kit";
import { h_flex, v_flex } from "gpui-base";
import { runAction } from "core/actions";
import { renderConnectionProblem } from "core/component-library";
import { getShownTab, getTabInFront, putTabInFront, showTab } from "core/tabs";
import { getTheme } from "core/theme";
import { TextField, TextFieldState } from "core/ui";

/** Long enough for a click to end. */
const MILLISECONDS_OF_A_CLICK = 200;

/** Make one in `init()` and keep it, because it remembers things. */
export class AddressField {
  constructor() {
    /** Why the typed text couldn't be opened. */
    this.problem = "";
    this.isTyping = false;
    this.hasSelectedEverything = false;
    /** What the field shows while nobody types in it. */
    this.shownText = "";
    this.field = TextFieldState.new("Search or enter address…");
    this.field.on("focus", (event, cx) => this.startTyping(cx));
    this.field.on("blur", (event, cx) => this.stopTyping(cx));
    this.field.on("submit", (event, cx) => this.openTypedText(cx));
  }

  /** Gives it the keyboard, so that typing replaces the address. */
  focus() {
    this.showWholeAddress();
    this.field.focus();
    this.hasSelectedEverything = true;
    this.field.select_all();
  }

  render() {
    const theme = getTheme();
    if (!this.isTyping) this.showText(shorten(getTabInFront()));
    return v_flex().flex_none().gap(4)
      .child(h_flex().id("address").h(36).items_center().rounded(10)
        .bg(this.isTyping ? theme.background : theme.secondary)
        .border_1().border_color(this.isTyping ? theme.ring : theme.secondary)
        // Behind the whole panel is an area that moves the window.
        .on_mouse_down("left", (event, cx) => cx.stop_propagation())
        .on_key_down((event, cx) => {
          if (event.keystroke === "escape") this.giveKeyboardToPage(cx);
        })
        .children(this.isTyping ? [] : renderConnectionProblem("connection-problem", getTabInFront(),
          { background: theme.secondary })
          .map((sign) => sign.ml(6).mr(-6)))
        .child(h_flex().id("address-text").flex_1().min_w_0().h_full().px(4).items_center()
          // Only here, because a click on the sign beside it doesn't start typing. And not as soon as
          // the field has the keyboard, because the same click then puts the cursor somewhere.
          .on_mouse_up("left", (event, cx) => {
            if (!this.isTyping) this.field.focus();
            this.selectEverythingOnce(cx);
          })
          .child(TextField.new(this.field).plain().accessibility_label("Address")
            .flex_1().min_w_0().h(30))))
      .when(this.problem !== "", (column) => column.child(
        div().px(8).whitespace_normal().text_size(12).text_color(theme.destructive)
          .child(this.problem)));
  }

  showText(text) {
    if (this.shownText === text) return;
    this.shownText = text;
    this.field.set_value(text);
  }

  showWholeAddress() {
    if (this.isTyping) return;
    this.isTyping = true;
    this.showText(getTabInFront()?.url ?? "");
  }

  startTyping(cx) {
    this.showWholeAddress();
    this.problem = "";
    cx.notify();
    // The text has just become another, which undoes a selection.
    if (this.hasSelectedEverything) return this.selectSoon(cx);
    // In case nobody tells it that the mouse button went up.
    const before = this.field.value();
    cx.spawn(async (cx) => {
      await cx.sleep(MILLISECONDS_OF_A_CLICK);
      if (this.isTyping && this.field.value() === before) this.selectEverythingOnce(cx);
    });
  }

  /** So that typing replaces the old address. The next click puts the cursor somewhere. */
  selectEverythingOnce(cx) {
    if (this.hasSelectedEverything) return;
    this.hasSelectedEverything = true;
    this.selectSoon(cx);
  }

  /** After the click is over, because that puts the cursor somewhere. */
  selectSoon(cx) {
    cx.spawn(async (cx) => {
      await cx.sleep(0);
      this.field.select_all();
      cx.notify();
    });
  }

  stopTyping(cx) {
    this.isTyping = false;
    this.hasSelectedEverything = false;
    // Whatever was typed but not opened goes away.
    this.shownText = null;
    cx.notify();
  }

  giveKeyboardToPage(cx) {
    this.stopTyping(cx);
    const tab = getTabInFront();
    if (!tab) return;
    // A tab in front that isn't on screen, such as a glance, stays where it is.
    if (tab.id === getShownTab()?.id) showTab(tab.id);
    else putTabInFront(tab.id);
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

/** Only the website, or the title of a mod. An address without encryption stays whole. */
function shorten(tab) {
  if (!tab) return "";
  if (tab.url.startsWith("mod://")) return tab.title || tab.url;
  return /^https:\/\/(?:[^/@]*@)?(?:www\.)?([^/?#]+)/.exec(tab.url)?.[1] ?? tab.url;
}
