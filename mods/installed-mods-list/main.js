// Every installed mod and what it does, in groups by type. It only shows them. It is made
// for a floating panel, but works in any.

import { View, div } from "gpui-kit";
import { v_flex } from "gpui-base";
import { getInstalledMods } from "core/mods";
import { getTheme } from "core/theme";

const GROUPS = [
  { type: "view", name: "View mods", does: "draw parts of the window" },
  { type: "data", name: "Data mods", does: "remember and decide" },
  { type: "site", name: "Site mods", does: "change websites" },
  { type: null, name: "Can't be read", does: "the mod.json has a mistake" },
];

export default class InstalledModsList extends View {
  render() {
    const mods = getInstalledMods();
    return v_flex().id("mods").size_full().overflow_y_scroll().px(14).py(12).gap(16)
      .children(GROUPS
        .map((group) => ({ ...group, mods: mods.filter(({ type }) => type === group.type) }))
        .filter((group) => group.mods.length > 0)
        .map((group) => this.renderGroup(group)));
  }

  renderGroup({ name, does, mods }) {
    return v_flex().flex_none().gap(8)
      .child(div().text_xs().text_color(getTheme().muted_foreground).child(`${name} · ${does}`))
      .children(mods.map((mod) => this.renderMod(mod)));
  }

  renderMod({ title, description }) {
    return v_flex().flex_none().gap(2)
      .child(div().font_medium().child(title))
      .when(description !== "", (row) => row.child(
        div().whitespace_normal().text_color(getTheme().muted_foreground).child(description)));
  }
}
