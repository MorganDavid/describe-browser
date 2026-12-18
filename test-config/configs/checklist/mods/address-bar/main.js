// The bar above the page. Everything in it comes from the component library, so that any other
// mod can have the same buttons.

import { View } from "gpui-kit";
import { h_flex } from "gpui-base";
import {
  AddressField,
  renderBackAndForwardButtons,
  renderDownloadsButton,
  renderNewTabButton,
  renderReloadButton,
} from "core/component-library";

export default class AddressBar extends View {
  /** What others can ask for, such as `shortcuts.json`. */
  actions = {
    focusAddressField: () => this.addressField.focus(),
  };

  init() {
    this.addressField = new AddressField();
  }

  render() {
    return h_flex().size_full().px(8).gap(4)
      .child(renderBackAndForwardButtons())
      .child(renderReloadButton())
      .child(this.addressField.render())
      .child(renderNewTabButton())
      .child(renderDownloadsButton());
  }
}
