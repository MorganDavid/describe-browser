// Every installed mod and what it does, in groups by type. It only shows them. It is made
// for a floating panel, but works in any.

import { View, div, svg } from "gpui-kit";
import { h_flex, v_flex } from "gpui-base";
import { getInstalledMods } from "core/mods";
import { getTheme } from "core/theme";

const GROUPS = [
  { type: "view", icon: "panel-left", name: "View mods", about: "Add visual elements, like menus and tab lists" },
  { type: "data", icon: "database", name: "Data mods", about: "Store and manipulate data" },
  { type: "site", icon: "globe", name: "Site mods", about: "Safari extensions. Change how websites behave" },
  { type: null, icon: "triangle-alert", name: "Can't be read", about: "There is a mistake in mod.json" },
];

export default class InstalledModsList extends View {
  render() {
    const mods = getInstalledMods();
    return v_flex().id("mods").size_full().overflow_y_scroll().px(20).pt(20).pb(24).gap(32)
      .children(GROUPS
        .map((group) => ({ ...group, mods: mods.filter(({ type }) => type === group.type) }))
        .filter((group) => group.mods.length > 0)
        .map((group) => this.renderGroup(group)));
  }

  renderGroup({ icon, name, about, mods }) {
    const theme = getTheme();
    return v_flex().flex_none().gap(12)
      .child(h_flex().items_center().gap(12)
        .child(h_flex().flex_none().size(40).items_center().justify_center().rounded(10)
          .bg(theme.secondary)
          .child(svg(`icons/${icon}.svg`).size(20).text_color(theme.foreground)))
        .child(v_flex().flex_1().min_w_0()
          .child(div().text_size(20).line_height(1.3).font_semibold().child(name))
          .child(div().text_size(14).line_height(1.45).text_color(theme.muted_foreground).child(about))))
      .child(v_flex().rounded(12).border_1().border_color(theme.border).bg(theme.background)
        .children(mods.map((mod, index) => this.renderMod(mod, index === 0))));
  }

  renderMod({ title, description }, isFirst) {
    const theme = getTheme();
    return v_flex().flex_none().px(16).py(13).gap(3)
      .when(!isFirst, (row) => row.border_t_1().border_color(theme.border))
      .child(div().text_size(16).line_height(1.35).font_semibold().child(title))
      .when(description !== "", (row) => row.child(
        div().text_size(14).line_height(1.45).whitespace_normal()
          .text_color(theme.muted_foreground).child(description)));
  }
}
