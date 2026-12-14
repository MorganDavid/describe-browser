import { div } from "gpui-kit";
import { runAction } from "core/actions";
import { getRunningDownloads } from "core/downloads";
import { getTheme } from "core/theme";
import { IconButton } from "core/ui";

/** Opens the list of downloads. It has a dot while something is downloading. */
export function renderDownloadsButton() {
  const count = getRunningDownloads().length;
  const tooltip = count === 0 ? "Downloads" : `Downloading ${count} ${count === 1 ? "file" : "files"}`;
  return div().relative().flex_none()
    .child(IconButton.new("downloads", "download").small().tooltip(tooltip)
      .on_click(() => runAction("downloads-list.openFloatingPanel")))
    .when(count > 0, (button) => button.child(
      div().absolute().top(3).right(3).size(8).rounded(4).bg(getTheme().primary)));
}
