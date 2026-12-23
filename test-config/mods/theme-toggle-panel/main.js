// One button, which switches the whole window between light and dark.

import { View } from "gpui-kit";
import { h_flex } from "gpui-base";
import { Button } from "core/ui";
import { getAppearance, setAppearance } from "core/theme";

export default class ThemeTogglePanel extends View {
  render() {
    const isDark = getAppearance() === "dark";
    return h_flex().p(8).child(Button.new("toggle-theme")
      .label(isDark ? "Switch to light" : "Switch to dark")
      .on_click(() => setAppearance(isDark ? "light" : "dark")));
  }
}
