declare module "core/mods" {
  // For view mods only.

  /** A mod of the config in use. It may not work. */
  export interface InstalledMod {
    /** The name of its folder. */
    readonly id: string;
    /** The folder's name if its `mod.json` has none. */
    readonly title: string;
    /** Empty if its `mod.json` has none. */
    readonly description: string;
    /** `null` if its `mod.json` can't be read. */
    readonly type: "view" | "data" | "site" | null;
    /** Whether it is on. It may still not work. */
    readonly isEnabled: boolean;
  }
  /** Every installed mod, by title. Your view draws again by itself when this changes. */
  export function getInstalledMods(): readonly InstalledMod[];
  /**
   * Turns a mod on or off in the config in use, as `enabled` in its `mod.json` does. Within 2
   * seconds, it starts or is gone. Not while drawing. Fails if its `mod.json` has a mistake, and
   * while a template runs from the app.
   */
  export function setModEnabled(id: string, isEnabled: boolean): void;
}
