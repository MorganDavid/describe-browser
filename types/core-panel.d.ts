declare module "core/panel" {
  // For view mods only.

  /**
   * Closes the floating panel that this view is in, such as after Enter in a search box. In
   * an ordinary panel it does nothing, so the same mod works in both. Works in clicks and
   * other events, but not while drawing. It closes just after the event.
   */
  export function closeFloatingPanel(): void;

  /**
   * What is beside a docked panel at each edge, as on screen: `"pages"`, the ID of another panel
   * (its `id`, or else its mod), `"terminal"` for a terminal (`terminalId`), `"several"` for a row or column with more than one entry along
   * that edge, or `null` at the edge of the window. Hidden panels are skipped, unless
   * `includeHidden`: then it is as in `layout.json`. A hidden panel that slides in gets where it
   * would be. The browser draws no lines between panels, so a mod uses this to draw its own on
   * the right side. Its view draws again when a panel is hidden or shown, or `layout.json`
   * changes. `null` outside a view mod.
   */
  export function getPanelPosition(options?: { includeHidden?: boolean }): PanelPosition | null;

  /**
   * Does what a press on the line along this edge of the panel does: starts dragging it, or puts
   * back the sizes from `layout.json` on the second press of a double-click. Pass the event that
   * `on_mouse_down` gives. Nothing happens where `canDrag` of that edge is false. Usually through
   * `renderPanelResizeHandle` of `core/component-library`. Works in events, not while drawing.
   */
  export function startDraggingEdgeOfPanel(
    edge: Edge,
    press: { position: { x: number; y: number }; click_count: number },
  ): void;

  export type Edge = "left" | "right" | "top" | "bottom";

  export type WhatIsBeside = "pages" | "terminal" | "several" | string | null;

  export type PanelPosition =
    | {
      type: "docked";
      left: WhatIsBeside;
      right: WhatIsBeside;
      top: WhatIsBeside;
      bottom: WhatIsBeside;
      /**
       * Whether each edge is on a line that the user can drag, as on screen. The line is the
       * panel's own, or that of the row or column it is at the start or end of. False at the
       * edge of the window, while the panel slides in, and where one side of the line isn't
       * `resizable`.
       */
      canDrag: { left: boolean; right: boolean; top: boolean; bottom: boolean };
    }
    | { type: "floating" }
    | { type: "inTab" };
}
