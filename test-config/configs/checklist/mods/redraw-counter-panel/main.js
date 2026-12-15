// Says how often its own code ran. It reads nothing, so a change of a tab or page never
// runs it. Only a switch between dark and light does, because that runs every view.

import { View } from "gpui-kit";
import { h_flex } from "gpui-base";

export default class RedrawCounterPanel extends View {
  render() {
    this.timesRun = (this.timesRun ?? 0) + 1;
    const text = `The code of this panel ran ${this.timesRun}×`;
    console.log(text);
    return h_flex().size_full().px(12).child(text);
  }
}
