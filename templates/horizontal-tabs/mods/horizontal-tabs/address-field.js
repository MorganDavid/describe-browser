// The address inside the tab on screen. It is plain text until you click it or press Cmd+L, and only
// then a text field. So the tab can be dragged by its address, and a click always selects all of it.
// While you type, suggestions are below it. Up and Down choose one, and Enter opens it.

import { div, svg } from "gpui-kit";
import { h_flex } from "gpui-base";
import { runAction } from "core/actions";
import { describeConnectionProblem, renderConnectionProblem } from "core/component-library";
import { getShownTab, navigateTab, openTab, showTab } from "core/tabs";
import { getTheme } from "core/theme";
import { TextField, TextFieldState } from "core/ui";
import { SuggestionsBelowAddress } from "./suggestions-below-address.js";

const WHAT_TO_TYPE = "Search or enter address…";

/** Make one in `init()` and keep it, because it remembers things. */
export class AddressField {
  /** @param {any} cx The one that `init()` gets. Unlike that of an event, it can be kept. */
  constructor(cx) {
    this.cx = cx;
    this.isTyping = false;
    /** Whether the text is still the address of the tab, and nothing was typed. */
    this.isAddressOfTab = false;
    /** Why the typed text couldn't be opened. */
    this.problem = "";
    this.field = TextFieldState.new(WHAT_TO_TYPE);
    this.field.on("blur", () => this.stopTyping());
    this.field.on("change", (event, cx) => {
      this.isAddressOfTab = false;
      this.suggestions.chooseFirst();
      cx.notify();
    });
    this.field.on("submit", () => this.openChosen());
    this.suggestions = new SuggestionsBelowAddress((row) => this.openRow(row));
  }

  /** Gives it the keyboard, with all of `text` selected, so that typing replaces it. */
  startTyping(text) {
    this.isTyping = true;
    this.isAddressOfTab = text !== "";
    this.suggestions.chooseFirst();
    this.problem = "";
    this.field.set_value(text);
    this.field.focus();
    if (text !== "") this.selectEverythingSoon();
    this.cx.notify();
  }

  /** Not at once, because the new text would undo the selection. */
  selectEverythingSoon() {
    this.cx.spawn(async (cx) => {
      await cx.sleep(0);
      if (!this.isTyping) return;
      this.field.select_all();
      cx.notify();
    });
  }

  /** Whatever was typed but not opened goes away. */
  stopTyping() {
    this.isTyping = false;
    this.cx.notify();
  }

  giveKeyboardToPage() {
    this.stopTyping();
    const tab = getShownTab();
    if (tab) showTab(tab.id);
  }

  openChosen() {
    const text = this.field.value().trim();
    // Not from the rows, which may be from before the last letter.
    if (text !== "" && this.suggestions.chosen === 0) return this.openTypedText(text);
    const row = this.suggestions.getChosenRow();
    if (row) this.openRow(row);
    else this.giveKeyboardToPage();
  }

  /**
   * Like everything that you open with the address, a page opens in the tab on screen.
   * @param {import("./suggestions-below-address.js").SuggestionRow} row
   */
  openRow(row) {
    if (row.type === "typed") return this.openTypedText(row.title);
    if (row.type === "tab") {
      this.stopTyping();
      return showTab(row.id);
    }
    const tab = getShownTab();
    this.giveKeyboardToPage();
    if (tab) navigateTab(tab.id, row.url);
    else openTab(row.url);
  }

  /** @param {string} text */
  openTypedText(text) {
    const tabId = getShownTab()?.id ?? null;
    this.giveKeyboardToPage();
    this.cx.spawn(async (cx) => {
      try {
        await runAction("tab-opener.openTypedText", { text, tabId });
      } catch (error) {
        this.problem = error.message;
        cx.notify();
      }
    });
  }

  /**
   * @param {string} url Nothing for a blank tab.
   * @param {import("core/tabs").Certificate | null} certificate
   */
  render(url, certificate) {
    if (this.isTyping) return this.renderTextField();
    if (url === "") {
      return div().flex_1().min_w_0().truncate()
        .text_color(getTheme().muted_foreground).child(WHAT_TO_TYPE);
    }
    return renderAddress(url, certificate);
  }

  /** Goes in the box around the address, which must be `.relative()`. */
  renderSuggestions() {
    return this.suggestions.render(this.field.value(), this.isAddressOfTab);
  }

  renderTextField() {
    return div().id("address").flex_1().min_w_0()
      // Selecting text must not drag the tab.
      .on_mouse_down("left", (event, cx) => cx.stop_propagation())
      .on_key_down((event, cx) => {
        if (event.keystroke === "escape") this.giveKeyboardToPage();
        else this.suggestions.moveWithKeys(event.keystroke, cx);
      })
      .child(TextField.new(this.field).plain().accessibility_label("Address").w_full().h(28).px(0));
  }
}

/** The website stands out, because that is what tells you where you are. */
function renderAddress(url, certificate) {
  const quiet = getTheme().muted_foreground;
  const { website, rest, isEncrypted } = splitAddress(url);
  const tab = { url, certificate };
  const hasProblem = describeConnectionProblem(tab) !== null;
  return h_flex().flex_1().min_w_0().items_center()
    .children(renderConnectionProblem("connection-problem", tab))
    .when(isEncrypted !== null && !hasProblem, (row) => row.child(
      svg(`icons/${isEncrypted ? "lock" : "lock-open"}.svg`).flex_none().size(12).mr(6).text_color(quiet)))
    .child(div().min_w_0().truncate().child(website))
    .child(div().flex_1().min_w_0().truncate().text_color(quiet).child(rest));
}

/** `isEncrypted` is `null` if that says nothing, such as for a mod. */
function splitAddress(url) {
  const parts = /^(https?):\/\/(?:[^/?#]*@)?(?:www\.)?([^/?#]+)(.*)$/is.exec(url);
  if (!parts) return { website: url, rest: "", isEncrypted: null };
  const [, protocol, website, rest] = parts;
  return { website, rest: rest === "/" ? "" : rest, isEncrypted: protocol.toLowerCase() === "https" };
}
