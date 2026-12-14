import { getShownTab, reloadTab } from "core/tabs";
import { IconButton } from "core/ui";

/**
 * Reloads the tab on screen. Its icon turns while the page loads. It can be pressed then too,
 * because a page that is stuck may need another try.
 */
export function renderReloadButton() {
  const tab = getShownTab();
  return IconButton.new("reload", "rotate-cw").small().tooltip("Reload").disabled(!tab)
    .turning(tab?.live === "loading")
    .on_click(() => reloadTab(tab.id));
}
