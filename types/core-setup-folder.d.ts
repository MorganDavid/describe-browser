declare module "core/setup-folder" {
  // For view mods only.

  /**
   * The full path of the setup folder that this browser uses, such as
   * `/Users/you/.config/describe-browser`. It stays the same until the browser closes, and works
   * anywhere, also while drawing. `showFileInFinder()` of `core/downloads` can show it.
   *
   * It may have spaces or quotes in it. So in a command to copy, put it between single quotes,
   * with each `'` in it written as `'\''`.
   */
  export function getSetupFolderPath(): string;
}
