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
  }
  /** Every installed mod that isn't turned off, by title. Your view draws again by itself when this changes. */
  export function getInstalledMods(): readonly InstalledMod[];
}
