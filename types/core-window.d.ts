declare module "core/window" {
  // For view mods only.

  /**
   * Whether the window is in full screen. Then macOS shows its red, yellow and green buttons at
   * the top of the screen, and `SystemTrafficLightButtons` from `core/ui` takes no space by
   * itself. A view that asked draws again when it changes.
   */
  export function isFullScreen(): boolean;
}
