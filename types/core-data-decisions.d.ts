declare module "core/data" {
  /** Returning nothing means "no opinion". */
  type Answer<Allowed> = Allowed | undefined | Promise<Allowed | undefined>;
  type ModifierKey = "cmd" | "shift" | "alt" | "ctrl";
  type LinkPlace = "here" | "newTab" | "backgroundTab";

  /**
   * What the browser asks before it goes on. You get 150 milliseconds in total, also
   * while one of your actions runs. The first mod with an opinion wins: yours by name,
   * then the shipped ones by name. Decisions can't change anything: use the event for that.
   * Return nothing if your rule doesn't apply, so that the next mod is asked:
   *
   *     decisions: {
   *       "download.onStartDecision"({ fileName }) {
   *         if (fileName.endsWith(".pdf")) return { where: "folder", folder: "~/Documents/PDFs" };
   *       },
   *     },
   */
  export interface Decisions {
    /**
     * A link was clicked. Where does it open? Return the same `url`, or another full
     * address to open instead, which isn't asked about again. `defaultWhere` is what
     * happens if nobody has an opinion: `newTab` if the website made the link that way.
     *
     * A new tab can get a `hiddenTabKind` and `isLeftOutOfTabLists` from its first moment, with
     * `newHiddenTabKind` and `newTabIsLeftOutOfTabLists`, such as a glance:
     * `{ where: "backgroundTab", url, newHiddenTabKind: "glance", newTabIsLeftOutOfTabLists: true }`.
     * They are about the tab that the link opens, so not with `here`.
     */
    "link.onPressDecision"?(question: {
      tabId: string,
      url: string,
      modifiers: ModifierKey[],
      mouseButton: "left" | "middle",
      defaultWhere: "here" | "newTab",
    }): Answer<
      | {
        where: LinkPlace,
        url: string,
        /** The new tab's `hiddenTabKind`. See `Tab`. Not with `here`. */
        newHiddenTabKind?: string,
        /** The new tab's `isLeftOutOfTabLists`. See `Tab`. Not with `here`. Default: `false`. */
        newTabIsLeftOutOfTabLists?: boolean,
      }
      | { where: "nowhere" }
    >;
    /**
     * The tab on screen is closing. Return the `id` of the open tab to show next.
     * Default: the most recently viewed one. Not asked if it was the last tab.
     */
    "tab.onCloseDecision"?(question: { closingTab: Tab }): Answer<string>;
    /**
     * A file is coming. Where does it go? `ask` shows you the save dialog, for as long as
     * you need. `folder` saves it there at once, and never replaces a file: it is a full path
     * or starts with `~/`, and is made if it isn't there. Not allowed are hidden folders,
     * `~/Library`, and the folders of the browser and your setup. `nowhere` doesn't download
     * it. `bytes` is `null` if the website doesn't say. Default: `ask`.
     */
    "download.onStartDecision"?(question: {
      tabId: string,
      url: string,
      fileName: string,
      bytes: number | null,
    }): Answer<{ where: "ask" } | { where: "folder", folder: string } | { where: "nowhere" }>;
  }
}
