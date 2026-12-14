declare module "core/data" {
  // For view mods only. A data mod can't use another data mod.

  /** The browser lists every installed data mod here, in `data-mods.d.ts`. */
  export interface InstalledDataMods {}

  type QueriesOf<Name extends keyof InstalledDataMods> =
    InstalledDataMods[Name] extends { queries: infer Queries } ? Queries : {};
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
   * draws again by itself when the result changes. Handle every `status`. Without arguments:
   * `readFromDataMod("history", "closedTabs")`.
   */
  export function readFromDataMod<
    Name extends keyof InstalledDataMods,
    Query extends keyof QueriesOf<Name>,
  >(
    dataMod: Name,
    query: Query,
    ...queryArguments: ArgumentsOf<QueriesOf<Name>[Query]>
  ): DataModReading<ResultOf<QueriesOf<Name>[Query]>>;
}
