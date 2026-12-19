declare module "core/window" {
  // For view mods only.

  /**
   * Whether the window is in full screen. Then macOS hides its red, yellow and green buttons, so
   * nothing has to leave room for them. A view that asked draws again when it changes.
   */
  export function isFullScreen(): boolean;
}
