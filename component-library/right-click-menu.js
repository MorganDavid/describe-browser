import { div, svg } from "gpui-kit";
import { h_flex, Popover, v_flex } from "gpui-base";
import { getTheme } from "core/theme";

const HEIGHT_OF_CHOICE = 36;

/**
 * @typedef {object} Choice
 * @property {string} label
 * @property {string} [icon] A Lucide icon, by its name: `"copy"`.
 * @property {(cx: any) => void} onChoose The menu has closed by then.
 */

/**
 * A menu that opens when you right-click something, with any choices. Up, Down and Enter work in
 * it too. Escape and a click outside close it.
 *
 * It remembers what is open, so make one in `init()` and keep it:
 * `this.rightClickMenu = new RightClickMenu()`. One is enough for a whole list. Then draw each
 * thing that has a menu with it:
 *
 * `this.rightClickMenu.renderAround(tab.id, row, () => [
 *   { label: "Reload", icon: "rotate-cw", onChoose: () => reloadTab(tab.id) },
 * ])`
 */
export class RightClickMenu {
  constructor() {
    /** The ID of what has its menu open, or `null`. */
    this.openFor = null;
    /** The place in the list of the choice that Enter takes, or `null`. */
    this.highlighted = null;
    this.heightOfContent = 0;
    /** What gets the keys. Only an event can make it. */
    this.focus = null;
  }

  /** To mark the thing that the open menu is about. */
  isOpenFor(id) {
    return this.openFor === id;
  }

  /**
   * The menu opens below `content`. `listChoices` is only called while it is open.
   *
   * @param {string} id Another one for each thing in this mod that has a menu.
   * @param {any} content
   * @param {() => Choice[]} listChoices
   * @param {{ width?: number, left?: number }} [place] `left` is how far the menu begins from
   *   the left of `content`. It can be less than 0.
   */
  renderAround(id, content, listChoices, { width = 290, left = 0 } = {}) {
    return div().id(`with-right-click-menu-${id}`).relative()
      .on_mouse_down("right", ({ bounds }, cx) => {
        this.focus ??= cx.focus_handle();
        this.heightOfContent = bounds?.height ?? HEIGHT_OF_CHOICE;
        this.highlighted = null;
        this.openFor = id;
        cx.notify();
      })
      .child(content)
      .when(this.isOpenFor(id), (around) =>
        around.child(this.renderOpenMenu(id, listChoices(), width, left)));
  }

  /**
   * It hangs on something invisible in front of the content. To move the menu, move that. With
   * `left()` on the menu itself, clicks on it would count as outside, and close it.
   */
  renderOpenMenu(id, choices, width, left) {
    return div().absolute().top(0).left(left)
      .child(Popover.new(`right-click-menu-${id}`).mouse_button("right").anchor("top_left")
        .trigger(div().w(width).h(this.heightOfContent))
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
      .w(width).p(4).rounded(12).bg(theme.background)
      .border_1().border_color(theme.border).shadow_lg()
      .on_key_down((event, cx) => this.hearKey(event.keystroke, choices, cx))
      // What is behind the menu would hear of it too.
      .on_mouse_down("left", (event, cx) => cx.stop_propagation())
      .children(choices.map((choice, place) => this.renderChoice(choice, place)));
  }

  renderChoice(choice, place) {
    const theme = getTheme();
    return h_flex().id(`choice-${place}`).role("menu_item")
      .h(HEIGHT_OF_CHOICE).px(10).gap(10).rounded(10)
      .when(this.highlighted === place, (row) => row.bg(theme.accent).aria_active_descendant())
      .on_hover((isHovered, cx) => {
        if (isHovered) this.highlight(place, cx);
        else if (this.highlighted === place) this.highlight(null, cx);
      })
      .when(choice.icon !== undefined, (row) => row.child(
        svg(`icons/${choice.icon}.svg`).flex_none().size(16).text_color(theme.muted_foreground)))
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
    this.close(cx);
    choice.onChoose(cx);
  }

  close(cx) {
    this.openFor = null;
    cx.notify();
  }
}
