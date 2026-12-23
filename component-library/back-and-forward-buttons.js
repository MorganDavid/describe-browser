import { h_flex } from "gpui-base";
import { getTabInFront, goBackInTab, goForwardInTab } from "core/tabs";
import { IconButton } from "core/ui";

/** Two buttons that go back and forward in the tab on screen. Each is faded if it has nowhere to go. */
export function renderBackAndForwardButtons() {
  const tab = getTabInFront();
  return h_flex().flex_none().gap(4)
    .child(IconButton.new("back", "arrow-left").small().tooltip("Back").disabled(!tab?.canGoBack)
      .on_click(() => goBackInTab(tab.id)))
    .child(IconButton.new("forward", "arrow-right").small().tooltip("Forward").disabled(!tab?.canGoForward)
      .on_click(() => goForwardInTab(tab.id)));
}
