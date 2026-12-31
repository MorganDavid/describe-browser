// Shows an image from a website: from one that `websitesThisModMayShowImagesFrom` in mod.json has,
// and from one that it doesn't have.

import { View } from "gpui-kit";
import { h_flex } from "gpui-base";
import { Button, Image } from "core/ui";

const LISTED = "https://avatars.githubusercontent.com/u/9919?s=128";
const NOT_LISTED = "https://example.org/image.png";

export default class WebsiteImagesPanel extends View {
  init() {
    this.address = null;
  }

  render() {
    return h_flex().size_full().px(12).gap(8)
      .child(this.renderButton("Show image", LISTED))
      .child(this.renderButton("Not listed", NOT_LISTED))
      .when(this.address !== null, (row) => row.child(Image.new(this.address).size(36).rounded(6)));
  }

  renderButton(label, address) {
    return Button.new(label).w(100).label(label).on_click((_, cx) => {
      this.address = address;
      cx.notify();
    });
  }
}
