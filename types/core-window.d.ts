declare module "core/window" {
  // For view mods only.

  /**
   * Whether the window is in full screen. Then macOS shows its red, yellow and green buttons at
   * the top of the screen, and `SystemTrafficLightButtons` from `core/ui` takes no space by
   * itself. A view that asked draws again when it changes.
   */
  export function isFullScreen(): boolean;
  /**
   * How round the corners of the page area are, in points: `cornerRadius` beside `"pages"` in
   * `layout.json`, or 0. Use it to round what covers the page area, such as a dimmed layer under
   * a floating panel at `"position": "pages"`, which would cover its corners otherwise. A
   * `TabPage` has these corners by itself. A view that asked draws again when it changes.
   */
  export function getCornerRadiusOfPages(): number;
}
