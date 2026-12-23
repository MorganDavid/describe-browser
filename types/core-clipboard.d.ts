declare module "core/clipboard" {
  // For view mods and data mods.

  /**
   * Puts text on the clipboard, the same one that Cmd+C and Cmd+V use. Works in clicks, and in
   * the actions and events of a data mod, but not while drawing, nor in a query or decision. No
   * mod can read the clipboard, or it could see every password that you copy. In a view mod,
   * `cx.write_to_clipboard(text)` does the same.
   */
  export function copyTextToClipboard(text: string): void;
}
