// A copy of `context-menu.js` from the component library, that looks like Windows 98 and has
// pictures instead of icons.

import { div } from "gpui-kit";
import { h_flex, Popover, v_flex } from "gpui-base";
import { getTheme } from "core/theme";
import { Image } from "core/ui";
import { raised } from "./windows-98.js";

const HEIGHT_OF_CHOICE = 26;

/**
 * @typedef {object} Choice
 * @property {string} label
 * @property {string} [image] A picture of 16 or 20 pixels, by its name in `images/windows-98/`.
 * @property {boolean} [isDisabled]
 * @property {boolean} [startsGroup] Whether there is a line above it.
 * @property {(cx: any) => void} onChoose The menu has closed by then.
 */

/**
 * A menu with any choices, below what it is about. Up, Down and Enter work in it too. Escape and
 * a click outside close it. Anything can open it. For a right-click, use
 * `renderWithRightClickMenu` below.
 *
 * It remembers what is open, so make one in `init()` and keep it:
 * `this.contextMenu = new ContextMenu()`. One is enough for a whole list.
 *
 * To open it with something else, such as a button:
 *
 * `this.contextMenu.renderBelow("more", button
 *   .on_click((event, cx) => this.contextMenu.open("more", cx)), () => [
 *   { label: "Refresh", image: "toolbar-colour/refresh.png", onChoose: () => reloadTab(tab.id) },
 * ])`
 */
export class ContextMenu {
  constructor() {
    /** The ID of what has its menu open, or `null`. */
    this.openFor = null;
    /** The place in the list of the choice that Enter takes, or `null`. */
    this.highlighted = null;
    /** What gets the keys. Only an event can make it. */
    this.focus = null;
  }

  /** `id` is what was given to `renderBelow`. Any other menu of this one closes. */
  open(id, cx) {
    this.focus ??= cx.focus_handle();
    this.highlighted = null;
    this.openFor = id;
    cx.notify();
  }

  /** To mark the thing that the open menu is about. */
  isOpenFor(id) {
    return this.openFor === id;
  }

  /**
   * Draws `content`, and the menu below it while that is open. `listChoices` is only called then.
   *
   * @param {string} id Another one for each thing in this mod that has a menu.
   * @param {any} content
   * @param {() => Choice[]} listChoices
   * @param {{ width?: number, left?: number }} [place] `left` is how far the menu begins from
   *   the left of `content`. It can be less than 0.
   */
  renderBelow(id, content, listChoices, { width = 290, left = 0 } = {}) {
    return div().id(`with-context-menu-${id}`).relative()
      .child(content)
      .when(this.isOpenFor(id), (around) =>
        around.child(this.renderOpenMenu(id, listChoices(), width, left)));
  }

  /**
   * It hangs on something invisible at the bottom of the content. To move the menu, move that.
   * With `left()` on the menu itself, clicks on it would count as outside, and close it.
   */
  renderOpenMenu(id, choices, width, left) {
    return div().absolute().bottom(0).left(left)
      .child(Popover.new(`context-menu-${id}`).anchor("top_left")
        .trigger(div().w(width).h(0))
        .track_focus(this.focus)
        .open(true)
        .on_open_change((isOpen, cx) => {
          // Another one may be open by now.
          if (!isOpen && this.isOpenFor(id)) this.close(cx);
        })
        .content(this.renderChoices(choices, width)));
  }

  renderChoices(choices, width) {
    const theme = getTheme();
    return v_flex().id("choices").role("menu").track_focus(this.focus)
      .w(width).p(3).bg(theme.surface).shadow(raised())
      .on_key_down((event, cx) => this.hearKey(event.keystroke, choices, cx))
      // What is behind the menu would hear of it too.
      .on_mouse_down("left", (event, cx) => cx.stop_propagation())
      .children(choices.map((choice, place) => this.renderChoice(choice, place)));
  }

  renderChoice(choice, place) {
    const theme = getTheme();
    const isHighlighted = this.highlighted === place && !choice.isDisabled;
    return h_flex().id(`choice-${place}`).role("menu_item")
      .h(HEIGHT_OF_CHOICE).px(6).gap(8)
      .when(choice.startsGroup === true, (row) => row.border_t_1().border_color(theme.border))
      .when(choice.isDisabled === true, (row) => row.text_color(theme.border))
      .when(isHighlighted, (row) => row.bg(theme.primary).text_color(theme.primary_foreground)
        .aria_active_descendant())
      .on_hover((isHovered, cx) => {
        if (isHovered) this.highlight(place, cx);
        else if (this.highlighted === place) this.highlight(null, cx);
      })
      // As wide for every choice, so that all labels begin below each other.
      .child(h_flex().flex_none().size(20).items_center().justify_center()
        .when(choice.image !== undefined, (place) => place.child(Image.new(`windows-98/${choice.image}`))))
      .child(div().flex_1().min_w_0().truncate().child(choice.label))
      .on_click((event, cx) => this.choose(choice, cx));
  }

  hearKey(key, choices, cx) {
    const last = choices.length - 1;
    const now = this.highlighted;
    if (key === "down") this.highlight(now === null || now === last ? 0 : now + 1, cx);
    else if (key === "up") this.highlight(now === null || now === 0 ? last : now - 1, cx);
    else if (key === "enter" && choices[now]) this.choose(choices[now], cx);
    else return;
    cx.stop_propagation();
  }

  highlight(place, cx) {
    this.highlighted = place;
    cx.notify();
  }

  choose(choice, cx) {
    if (choice.isDisabled) return;
    this.close(cx);
    choice.onChoose(cx);
  }

  close(cx) {
    this.openFor = null;
    cx.notify();
  }
}

/**
 * Draws `content`, and opens the menu below it when you right-click that. The rest is as in
 * `renderBelow`:
 *
 * `renderWithRightClickMenu(this.contextMenu, tab.id, row, () => [
 *   { label: "Refresh", image: "toolbar-colour/refresh.png", onChoose: () => reloadTab(tab.id) },
 * ])`
 *
 * @param {ContextMenu} contextMenu
 * @param {string} id
 * @param {any} content
 * @param {() => Choice[]} listChoices
 * @param {{ width?: number, left?: number }} [place]
 */
export function renderWithRightClickMenu(contextMenu, id, content, listChoices, place) {
  return contextMenu.renderBelow(id, content, listChoices, place)
    .on_mouse_down("right", (event, cx) => contextMenu.open(id, cx));
}
