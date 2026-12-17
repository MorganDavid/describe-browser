// One text field, to try a frameless floating panel with. What you type opens in a new tab. Below
// it are the same suggestions as in the template vertical-tabs, with another look: only names, to click.

import { View, div } from "gpui-kit";
import { v_flex } from "gpui-base";
import { SearchSuggestions } from "core/component-library";
import { closeFloatingPanel } from "core/panel";
import { getTheme } from "core/theme";
import { TextField, TextFieldState } from "core/ui";

export default class PretendSearchBox extends View {
  init() {
    this.problem = "";
    this.searchSuggestions = new SearchSuggestions({ mostRows: 4, mostTabs: 1 });
    this.field = TextFieldState.new("Search, or type an address");
    this.field.on("change", (event, cx) => cx.notify());
    this.field.on("submit", (event, cx) => this.closeAfter(
      () => this.searchSuggestions.openTypedText(this.field.value()), cx));
  }

  render() {
    const theme = getTheme();
    return v_flex().id("box").w("40rem").p(12).gap(4).rounded(14)
      .bg(theme.background).border_1().border_color(theme.border).shadow_xl()
      .child(TextField.new(this.field).accessibility_label("Search, or type an address").h(32))
      .children(this.searchSuggestions.findRows(this.field.value()).map((row) =>
        div().id(`${row.type}-${row.id}`).h(28).px(10).truncate().cursor_pointer()
          .on_click((event, cx) => this.closeAfter(() => this.searchSuggestions.openRow(row), cx))
          .child(`${NAMES_OF_TYPES[row.type]}: ${row.title}`)))
      .when(this.problem !== "", (box) => box.child(
        div().text_color(theme.destructive).child(this.problem)));
  }

  closeAfter(openSomething, cx) {
    cx.spawn(async (cx) => {
      try {
        await openSomething();
        closeFloatingPanel();
      } catch (error) {
        this.problem = error.message;
        cx.notify();
      }
    });
  }
}

const NAMES_OF_TYPES = { typed: "Typed", tab: "Open tab", page: "Open again", visit: "Visited" };
