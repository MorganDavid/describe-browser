// Tries `highlightRanges` and `scrollToRange` of `core/page` by themselves. It takes the
// second “vegetable” on the page, so that you can see that a mod chooses what it colours.

import { View } from "gpui-kit";
import { h_flex } from "gpui-base";
import { findInPage, highlightRanges, scrollToRange } from "core/page";
import { getShownTab } from "core/tabs";
import { Button } from "core/ui";

const WORD = "vegetable";

export default class PageTextPanel extends View {
  render() {
    return h_flex().size_full().px(12).gap(8)
      .child(this.renderButton("Colour a word", (tabId, range) => this.color(tabId, [range])))
      .child(this.renderButton("Scroll to it", (tabId, range) => scrollToRange({ tabId, range })))
      .child(this.renderButton("Remove colour", (tabId) => this.color(tabId, [])));
  }

  renderButton(label, act) {
    return Button.new(label).w(120).label(label).on_click((event, cx) => {
      cx.spawn(async () => {
        const tabId = getShownTab()?.id;
        if (!tabId) return;
        const { matches } = await findInPage({ tabId, text: WORD, wholeWords: true });
        if (matches.length > 1) act(tabId, matches[1].range);
      });
    });
  }

  color(tabId, ranges) {
    highlightRanges({ tabId, highlightName: "one word", ranges, themeColor: "selection" });
  }
}
