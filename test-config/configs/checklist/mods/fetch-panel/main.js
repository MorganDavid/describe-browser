// Tries `fetch`: with a website that `websitesThisModMayFetchFrom` in mod.json has, and with
// one that it doesn't have.

import { View, div } from "gpui-kit";
import { h_flex } from "gpui-base";
import { Button } from "core/ui";

const LISTED = "https://example.com/";
const NOT_LISTED = "https://example.org/";

export default class FetchPanel extends View {
  init() {
    this.result = "Nothing fetched yet";
  }

  async fetchPage(address, cx) {
    try {
      const answer = await fetch(address);
      const text = await answer.text();
      const [, title = "no title"] = /<title>([^<]*)/.exec(text) ?? [];
      this.result = `${answer.status}: ${title}`;
    } catch (error) {
      this.result = error.message;
    }
    console.log(`fetched ${this.result}`);
    cx.notify();
  }

  render() {
    return h_flex().size_full().px(12).gap(8)
      .child(this.renderButton("Fetch", LISTED))
      .child(this.renderButton("Not listed", NOT_LISTED))
      .child(div().id("result").flex_1().min_w_0().truncate().text_xs().tooltip(this.result).child(this.result));
  }

  renderButton(label, address) {
    return Button.new(label).w(90).label(label).on_click((_, cx) => this.fetchPage(address, cx));
  }
}
