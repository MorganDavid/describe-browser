declare module "core/data" {
  // For view mods only. A data mod can't use another data mod.

  /** The browser lists every installed data mod here, in `data-mods.d.ts`. */
  export interface InstalledDataMods {}

  type FunctionsOf<Name extends keyof InstalledDataMods, Group extends "queries" | "actions"> =
    InstalledDataMods[Name] extends { [Key in Group]: infer Functions } ? Functions : {};
  type ArgumentsOf<Called> = Called extends (...given: infer Given) => any ? Given : never;
  type ResultOf<Called> = Called extends (...given: any) => infer Result ? Awaited<Result> : never;

  /** What is known now about the result of a query. */
  export interface DataModReading<Data = any> {
    /**
     * - `loading`: there is no result yet. Your view draws again when it comes.
     * - `ready`: `data` is the result.
     * - `missing`: no data mod with this name is installed.
     * - `error`: it failed, and `error` says why.
     */
    readonly status: "loading" | "ready" | "missing" | "error";
    /** The latest result that worked, or `null` if there never was one. */
    readonly data: Data | null;
    /** Only there if the status is `error`. */
    readonly error?: string;
  }

  /**
   * Reads a query of a data mod, while drawing. It never waits, and your view
   * draws again by itself when the result changes.
   */
  export function readFromDataMod<
    Name extends keyof InstalledDataMods,
    Query extends keyof FunctionsOf<Name, "queries">,
  >(
    dataMod: Name,
    query: Query,
    ...queryArguments: ArgumentsOf<FunctionsOf<Name, "queries">[Query]>
  ): DataModReading<ResultOf<FunctionsOf<Name, "queries">[Query]>>;
  /**
   * Asks a data mod for a change, in clicks and other events. The promise has what
   * the action returned, and fails if the action does.
   */
  export function runDataModAction<
    Name extends keyof InstalledDataMods,
    Action extends keyof FunctionsOf<Name, "actions">,
  >(
    dataMod: Name,
    action: Action,
    ...actionArguments: ArgumentsOf<FunctionsOf<Name, "actions">[Action]>
  ): Promise<ResultOf<FunctionsOf<Name, "actions">[Action]>>;
}
