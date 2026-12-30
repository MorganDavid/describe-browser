declare module "core/page" {
  // These work in clicks and other events, and in the actions and events of a data mod, but
  // not while drawing. A tab that has gone or hasn't loaded has no text, and isn't an error.

  /**
   * A part of the text of a page. It is plain data, so you can keep it. If the page has
   * changed and `text` isn't there any more, it is skipped.
   */
  export interface TextRange {
    readonly start: number;
    readonly end: number;
    readonly text: string;
    /** Which frame of the page it is in. Missing for the page itself. */
    readonly frame?: string;
  }

  export interface TextMatch {
    readonly range: TextRange;
    /** About 60 characters of text before it. It comes from a website, so only show it as text. */
    readonly before: string;
    readonly after: string;
  }

  /**
   * Needs `"permissions": ["pages:read-text"]` in this mod's `mod.json`.
   *
   * Finds text that can be seen on the page, also in frames. It changes nothing there. The
   * result is a copy from that moment, so search again if the page changes.
   */
  export function findInPage(options: {
    tabId: string,
    /** Without any text, there are no matches. */
    text: string,
    /** Whether "a" is not "A". Default: `false`. */
    matchCase?: boolean,
    /** Default: `false`. */
    wholeWords?: boolean,
    /** Whether "e" also finds "é". Default: `false`. */
    ignoreAccents?: boolean,
    /** Reads `text` as a regular expression. The promise fails if it has a mistake. Default: `false`. */
    pattern?: boolean,
    /** The most `matches` to return. Default: 1000. */
    limit?: number,
  }): Promise<{
    /** The full number, also above `limit`. */
    readonly count: number,
    readonly matches: readonly TextMatch[],
  }>;

  /**
   * Colours parts of the text. It replaces what this mod coloured in this tab under the same
   * `highlightName`, so an empty list removes it. The one that was set last is on top.
   *
   * It goes when the page loads another address. If a view mod set it, it also goes when
   * that closes or reloads.
   */
  export function highlightRanges(options: {
    tabId: string,
    /** Any text. Other mods can use the same without removing yours. */
    highlightName: string,
    ranges: readonly TextRange[],
    /** The name of a colour of the theme. Default: "highlight". */
    themeColor?: keyof import("core/theme").Theme,
  }): void;

  /** Scrolls until you can see it. Does nothing if you already can. */
  export function scrollToRange(options: { tabId: string, range: TextRange }): void;
}
