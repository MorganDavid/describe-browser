import { runAction } from "core/actions";
import { IconButton } from "core/ui";

/** Opens a new tab. The data mod `tab-opener` decides what it shows. */
export function renderNewTabButton() {
  return IconButton.new("new-tab", "plus").small().tooltip("New tab")
    .on_click(() => runAction("tab-opener.openNewTab"));
}
