declare module "core/secrets" {
  // For view mods and data mods. Needs "secrets" in "permissions" of the mod's mod.json.
  //
  // For a token or a password, which other programs, backups and agents must not read. In a
  // release of Describe they are in the user's Keychain. Never write a secret in a file, and never
  // ask the user to paste one into the chat: get it from a login page, or make a field for it with
  // `TextField` and `hide_what_is_typed()`.
  //
  // Each mod has its own, by the mod's name, in every config. A view mod can't read those of its
  // data mod. They stay when the mod is removed. Works in clicks, and in the actions and events of
  // a data mod, but not while drawing, nor in a query or decision. A promise fails if macOS or the
  // user refuses. No error has the secret in it: keep it out of `console.log` too.

  /**
   * Keeps a secret under a name, such as "spotifyRefreshToken", instead of the one that was there.
   * It is text that isn't empty, of at most 16 KB.
   */
  export function saveSecret(name: string, secret: string): Promise<void>;
  /** The secret with this name, or `null` if there is none. */
  export function getSecret(name: string): Promise<string | null>;
  /** Removes it. One that has gone already is fine. */
  export function deleteSecret(name: string): Promise<void>;
}
