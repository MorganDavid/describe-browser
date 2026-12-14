declare module "core/panel" {
  // For view mods only.

  /**
   * Closes the floating panel that this view is in, such as after Enter in a search box. In
   * an ordinary panel it does nothing, so the same mod works in both. Works in clicks and
   * other events, but not while drawing. It closes just after the event.
   */
  export function closeFloatingPanel(): void;
}
