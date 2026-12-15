// Tries a mod in a tab. It is an ordinary view mod, and nothing in it says where it is.
// The menu item “Open the Counter in a Tab” opens its address, mod://counter-page.

import { View, div } from "gpui-kit";
import { h_flex, v_flex } from "gpui-base";
import { openTab } from "core/tabs";
import { Button, TextField, TextFieldState } from "core/ui";

export default class CounterPage extends View {
  init() {
    this.count = 0;
    this.field = TextFieldState.new("What do you count?");
  }

  render() {
    return v_flex().size_full().p(24).gap(16)
      .child(div().h(32).text_xl().child(`Counted: ${this.count}`))
      .child(h_flex().h(32).gap(8)
        .child(Button.new("count").w(120).label("Count").on_click((event, cx) => this.countOne(cx)))
        .child(Button.new("website").w(160).label("Open a website")
          .on_click(() => openTab("https://example.com/"))))
      .child(div().w(288).child(TextField.new(this.field)));
  }

  countOne(cx) {
    this.count += 1;
    console.log(`counted ${this.count} ${this.field.value()}`);
    cx.notify();
  }
}
