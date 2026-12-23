import { h_flex } from "gpui-base";
import { getShownTab, goBackInTab, goForwardInTab } from "core/tabs";
import { IconButton } from "core/ui";

/** Two buttons that go back and forward in the tab on screen. */
export function renderBackAndForwardButtons() {
  const tab = getShownTab();
  return h_flex().flex_none().gap(4)
    .child(IconButton.new("back", "arrow-left").small().tooltip("Back").disabled(!tab)
      .on_click(() => goBackInTab(tab.id)))
    .child(IconButton.new("forward", "arrow-right").small().tooltip("Forward").disabled(!tab)
      .on_click(() => goForwardInTab(tab.id)));
}
