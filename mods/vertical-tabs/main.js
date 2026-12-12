// The list of open tabs. Click one to show it.

import { View, div } from "gpui-kit";
import { v_flex } from "gpui-base";
import { getOpenTabs, getShownTab, showTab } from "core/tabs";

export default class VerticalTabs extends View {
  render(cx) {
    const shownTab = getShownTab();
    return v_flex()
      .id("tabs")
      .size_full()
      .overflow_y_scroll()
      .p(8)
      .gap(4)
      .children(getOpenTabs().map((tab) => this.renderTab(tab, tab.id === shownTab?.id)));
  }

  renderTab(tab, isShown) {
    const name = tab.title || tab.url;
    return div()
      .id(tab.id)
      .flex_none()
      .px(8)
      .py(4)
      .rounded(6)
      .truncate()
      .hover((row) => row.bg("#e4e4e7"))
      .when(isShown, (row) => row.font_bold())
      .child(tab.live === "loading" ? `${name} …` : name)
      .on_click(() => showTab(tab.id));
  }
}
