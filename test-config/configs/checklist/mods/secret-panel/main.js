// Tries `core/secrets`: keeps what is typed in a field that hides it. It never shows or logs the
// secret, only whether there is one.

import { View, div } from "gpui-kit";
import { h_flex } from "gpui-base";
import { deleteSecret, getSecret, saveSecret } from "core/secrets";
import { Button, TextField, TextFieldState } from "core/ui";

const NAME = "secretOfTheChecklist";

export default class SecretPanel extends View {
  init(_props, cx) {
    this.cx = cx;
    this.field = TextFieldState.new("A secret");
    this.field.on("submit", () => this.saveWhatIsTyped());
    this.whatIsSaved = "";
    this.lookWhetherOneIsSaved();
  }

  async lookWhetherOneIsSaved() {
    try {
      this.whatIsSaved = (await getSecret(NAME)) === null ? "None saved" : "Saved";
    } catch (error) {
      this.whatIsSaved = error.message;
    }
    this.cx.notify();
    console.log(`secret: ${this.whatIsSaved}`);
  }

  async saveWhatIsTyped() {
    const secret = this.field.value();
    if (secret === "") return;
    await saveSecret(NAME, secret);
    this.field.set_value("");
    await this.lookWhetherOneIsSaved();
  }

  async forgetIt() {
    await deleteSecret(NAME);
    await this.lookWhetherOneIsSaved();
  }

  render() {
    return h_flex().size_full().px(12).gap(8)
      .child(div().w(160).child(TextField.new(this.field).hide_what_is_typed()))
      .child(Button.new("save").w(60).label("Save").on_click(() => this.saveWhatIsTyped()))
      .child(Button.new("forget").w(70).label("Forget").on_click(() => this.forgetIt()))
      .child(div().id("what is saved").flex_1().min_w_0().truncate().text_xs().tooltip(this.whatIsSaved).child(this.whatIsSaved));
  }
}
