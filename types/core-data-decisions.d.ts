declare module "core/data" {
  /** Returning nothing means "no opinion". */
  type Answer<Allowed> = Allowed | undefined | Promise<Allowed | undefined>;
  type ModifierKey = "cmd" | "shift" | "alt" | "ctrl";
  type LinkPlace = "here" | "newTab" | "backgroundTab";

  /**
   * What the browser asks before it goes on. You get 150 milliseconds in total, also
   * while one of your actions runs. The first mod with an opinion wins: yours by name,
   * then the shipped ones by name. Decisions can't change anything: use the event for that.
   */
  export interface Decisions {
    /**
     * A link was clicked. Where does it open? Return the same `url`, or another full
     * address to open instead, which isn't asked about again. `defaultWhere` is what
     * happens if nobody has an opinion: `newTab` if the website made the link that way.
     */
    "link.onPressDecision"?(question: {
      tabId: string,
      url: string,
      modifiers: ModifierKey[],
      mouseButton: "left" | "middle",
      defaultWhere: "here" | "newTab",
    }): Answer<{ where: LinkPlace, url: string } | { where: "nowhere" }>;
    /**
     * The tab on screen is closing. Return the `id` of the open tab to show next.
     * Default: the most recently viewed one. Not asked if it was the last tab.
     */
    "tab.onCloseDecision"?(question: { closingTab: Tab }): Answer<string>;
  }
}
