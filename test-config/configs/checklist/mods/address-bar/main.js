// The bar above the page. Everything in it comes from the component library, so that any other
// mod can have the same buttons.

import { View, div } from "gpui-kit";
import { h_flex } from "gpui-base";
import {
  AddressField,
  renderBackAndForwardButtons,
  renderConnectionProblem,
  renderDownloadsButton,
  renderNewTabButton,
  renderReloadButton,
} from "core/component-library";
import { getPanelPosition } from "core/panel";
import { getTabInFront } from "core/tabs";
import { getTheme } from "core/theme";
import { SystemTrafficLightButtons } from "core/ui";

export default class AddressBar extends View {
  /** What others can ask for, such as `shortcuts.json`. */
  actions = {
    focusAddressField: () => this.addressField.focus(),
  };

  init() {
    this.addressField = new AddressField();
  }

  render() {
    return h_flex().relative().size_full().px(8).gap(4)
      // The red, yellow and green buttons of macOS, when the tabs at the left are hidden.
      .children(isInTopLeftCorner() ? [SystemTrafficLightButtons.new().ml(5).mr(8)] : [])
      .child(renderBackAndForwardButtons())
      .child(renderReloadButton())
      // A red lock with a cross, only if something is wrong.
      .children(renderConnectionProblem("connection-problem", getTabInFront(), { background: getTheme().surface }))
      .child(this.addressField.render())
      .child(renderNewTabButton())
      .child(renderDownloadsButton())
      .children(renderLinesTowardWhatIsBeside());
  }
}

/** Whether nothing is at the left of this bar or above it. */
function isInTopLeftCorner() {
  const position = getPanelPosition();
  return position?.type === "docked" && position.left === null && position.top === null;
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
