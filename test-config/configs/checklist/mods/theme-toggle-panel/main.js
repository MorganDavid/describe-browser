// One switch, which turns the whole window light or dark.

import { View } from "gpui-kit";
import { h_flex } from "gpui-base";
import { Switch } from "core/ui";
import { getAppearance, setAppearance } from "core/theme";

export default class ThemeTogglePanel extends View {
  render() {
    return h_flex().p(14).child(Switch.new("dark").label("Dark")
      .checked(getAppearance() === "dark")
      .on_change((isOn) => setAppearance(isOn ? "dark" : "light")));
  }
}
