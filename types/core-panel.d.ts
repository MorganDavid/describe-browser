declare module "core/panel" {
  // For view mods only.

  /**
   * Closes the floating panel that this view is in, such as after Enter in a search box. In
   * an ordinary panel it does nothing, so the same mod works in both. Works in clicks and
   * other events, but not while drawing. It closes just after the event.
   */
  export function closeFloatingPanel(): void;

  /**
   * What is beside a docked panel at each edge, as in `layout.json`, also when it is hidden:
   * `"pages"`, the ID of another panel (its `id`, or else its mod), `"several"` for a row or
   * column with more than one entry along that edge, or `null` at the edge of the window. The
   * browser draws no lines between panels, so a mod uses this to draw its own on the right side.
   * Its view draws again when `layout.json` changes. `null` outside a view mod.
   */
  export function getPanelPosition(): PanelPosition | null;

  export type WhatIsBeside = "pages" | "several" | string | null;

  export type PanelPosition =
    | {
      type: "docked";
      left: WhatIsBeside;
      right: WhatIsBeside;
      top: WhatIsBeside;
      bottom: WhatIsBeside;
    }
    | { type: "floating" }
    | { type: "inTab" };
}
