import { getShownTab, reloadTab } from "core/tabs";
import { Button } from "core/ui";

/** Copied from the component library. This one has words, and reloads only a page that is ready. */
export function renderReloadButton() {
  const tab = getShownTab();
  const isLoading = tab?.live === "loading";
  return Button.new("own-reload").w(140).label(isLoading ? "Loading…" : "Reload").disabled(!tab || isLoading)
    .on_click(() => reloadTab(tab.id));
}
