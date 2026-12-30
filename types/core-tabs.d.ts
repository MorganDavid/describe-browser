declare module "core/tabs" {
  /** What a website showed to prove who it is. */
  export interface Certificate {
    /**
     * Why it can't be trusted, or `null` if nothing is wrong. The page is then the browser's
     * warning, or the user went on anyway. `other` breaks another rule of macOS.
     */
    readonly problem: null | "expired" | "notYetValid" | "wrongWebsite" | "notTrusted" | "revoked" | "other";
    /** Who has it, such as `example.com`. */
    readonly issuedTo: string;
    /** Who vouches for it, such as `Let's Encrypt`. Can be empty. */
    readonly issuedBy: string;
    /** The websites that it is for. They may begin with `*.`. */
    readonly websites: readonly string[];
    /** In milliseconds, like `Date.now()`. `null` if it doesn't say. */
    readonly validFrom: number | null;
    readonly validUntil: number | null;
  }

  /** A copy of what the browser knows about a tab. Changing it does nothing. */
  export interface Tab {
    /** A GUID. Permanent, and never used for another tab. */
    readonly id: string;
    /** Empty until the page has one. For a mod, the `title` in its `mod.json`. */
    readonly title: string;
    /** `mod://bookmarks-page` if the tab shows the view mod `bookmarks-page`, and not a page. */
    readonly url: string;
    /**
     * `none`: the tab is from before the browser was closed, and its page loads afresh when
     * it is shown.
     * `unloaded`: its page was unloaded to save memory, because it wasn't shown for a while
     * or too many were loaded. Showing it brings the page back where you were. Draw it dimmed.
     */
    readonly live: "none" | "loading" | "ready" | "unloaded";
    /**
     * Whether `goBackInTab()` has somewhere to go. After a restart it is `false`, because the
     * earlier pages of a tab aren't saved.
     */
    readonly canGoBack: boolean;
    /** The same, for `goForwardInTab()`. */
    readonly canGoForward: boolean;
    /**
     * The certificate of the website, also if nothing is wrong with it. Missing without one, such
     * as for `http://` or a mod, until the page begins to arrive, and after a restart until the
     * tab loads. `renderConnectionProblem` of `core/component-library` shows it if something is wrong.
     */
    readonly certificate?: Certificate;
    /** In milliseconds, like `Date.now()`. */
    readonly openedAt: number;
    /** When the tab was last on screen, in milliseconds. Missing if it never was. */
    readonly lastViewedAt?: number;
    /**
     * The `id` of the tab it was opened from, which may have closed since. Missing if
     * there is none, and after a restart.
     */
    readonly openerId?: string;
    /**
     * A kind that a mod gave the tab, such as `"glance"`, so that other mods can treat it
     * differently. Users never see it, and the browser doesn't look at it. It is there as soon as
     * the tab is. Missing if there is none, and after a restart.
     */
    readonly hiddenTabKind?: string;
    /**
     * Lists of tabs leave it out, such as a glance's tab: `tab-organizer` keeps it out of its
     * `items`, and Ctrl+Tab and its choice of the next tab skip it. Only when no other tab is
     * left does the browser's own choice of the next tab still show it. It is there as soon as the tab is.
     * `false` after a restart.
     */
    readonly isLeftOutOfTabLists: boolean;
  }

  // These work anywhere. Your view draws again by itself when tabs change.

  /** Every open tab, in the order they were opened. */
  export function getOpenTabs(): readonly Tab[];
  /** The tab on screen, or `null` if none is open. */
  export function getShownTab(): Tab | null;
  /**
   * The tab that shortcuts such as Cmd+W, Cmd+R and Cmd+F are about: its page has the keyboard,
   * or had it last. Usually the shown tab. Another one while a mod draws its page with `TabPage`,
   * such as over the shown tab or beside it, and it was clicked or put in front. Showing a tab,
   * or closing the one in front, makes the shown tab the one in front again. An address bar
   * should show this one. `null` if no tab is open.
   */
  export function getTabInFront(): Tab | null;

  // These work in clicks, and in the actions and events of a data mod, but not while
  // drawing. The change happens just after the event, so reading tabs before then shows the old
  // state. An ID of a tab that has gone does nothing. Text that isn't an ID, or
  // isn't a full address, is an error.

  /**
   * Opens a tab and shows it. Any address but `mod://` needs `"permissions": ["tabs:open-any-page"]`
   * in this mod's `mod.json`. `url` is a full address: "https://example.com", not "example.com".
   * "mod://bookmarks-page" opens that view mod, in one more tab if there is one already. The
   * action `tab-opener.openTypedText` shows the one that is open.
   *
   * A mod in a tab keeps running behind other tabs, and stops when its tab closes. Its own
   * actions only run while its tab is on screen. Its title is the one in `mod.json`. Long content
   * must scroll by itself. Open websites from it with `openTab()`: with `navigateTab()` the
   * website takes its place, and Back doesn't return to it. Websites can't open `mod://`.
   * Returns the tab's `id`, though `getOpenTabs()` doesn't have it until later.
   */
  export function openTab(url: string, options?: {
    /** `false` loads it in the background. Default: `true`. */
    show?: boolean,
    /** The `id` of the tab it is opened from. */
    openerId?: string | null,
    /** See `hiddenTabKind` of `Tab`. */
    hiddenTabKind?: string | null,
    /** See `isLeftOutOfTabLists` of `Tab`. Default: `false`. */
    isLeftOutOfTabLists?: boolean,
  }): string;
  /** Gives a tab another kind, or none with `null`. See `hiddenTabKind` of `Tab`. */
  export function setHiddenTabKind(id: string, hiddenTabKind: string | null): void;
  /** Leaves a tab out of lists of tabs, or puts it back with `false`. See `isLeftOutOfTabLists` of `Tab`. */
  export function setTabIsLeftOutOfTabLists(id: string, isLeftOutOfTabLists: boolean): void;
  export function showTab(id: string, options?: {
    /** `false` leaves the keyboard where it is. Default: `true`, so the page gets it. */
    focusPage?: boolean,
  }): void;
  /**
   * Makes a tab the one in front, and gives its page the keyboard, without showing it. Loads
   * its page if it has none. Use it for a tab whose page your mod draws with `TabPage`, such as
   * a preview over the shown tab: a click in that page does the same.
   */
  export function putTabInFront(id: string): void;
  /** Loads the page of a tab that is `none`, without showing it. */
  export function loadTab(id: string): void;
  /** If the tab is on screen, the most recently viewed one is shown next. */
  export function closeTab(id: string): void;
  /**
   * Loads a full address in a tab. One like "mod://bookmarks-page" shows that view mod there, and
   * any other needs `"permissions": ["tabs:open-any-page"]` in this mod's `mod.json`.
   */
  export function navigateTab(id: string, url: string): void;
  // These three do nothing in a tab that shows a mod.
  export function goBackInTab(id: string): void;
  export function goForwardInTab(id: string): void;
  export function reloadTab(id: string): void;
}
