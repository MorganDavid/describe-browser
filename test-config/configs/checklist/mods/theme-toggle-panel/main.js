// Three buttons, System, Light and Dark, which choose how the whole window looks. The
// chosen one is bright.

import { View } from "gpui-kit";
import { h_flex } from "gpui-base";
import { Button } from "core/ui";
import { getAppearanceChoice, setAppearance } from "core/theme";

/** @type {Array<["system" | "light" | "dark", string]>} */
const appearanceChoices = [["system", "System"], ["light", "Light"], ["dark", "Dark"]];

export default class ThemeTogglePanel extends View {
  render() {
    const chosenAppearance = getAppearanceChoice();
    return h_flex().p(6).gap(6).children(appearanceChoices.map(([appearanceChoice, label]) => {
      const button = Button.new(appearanceChoice).label(label)
        .on_click(() => setAppearance(appearanceChoice));
      return appearanceChoice === chosenAppearance ? button.primary() : button;
    }));
  }
}
