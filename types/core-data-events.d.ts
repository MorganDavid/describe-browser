declare module "core/data" {
  type Tab = import("core/tabs").Tab;
  type Download = import("core/downloads").Download;
  /** The name of a mod, `"page"` for a website, or `"browser"` for a shortcut or the browser itself. */
  type Asker = "page" | "browser" | (string & {});

  /**
   * What can happen. Each gets one object, and what it returns is ignored. A tab is a
   * copy from that moment, so it has the title of a tab that has closed. Things may have
   * changed since, so check `getOpenTabs()` before you change something.
   *
   * An event must not cause itself, such as opening a tab for every opened tab. There is no
   * event for a time of day. Only a view has a timer: `cx.timer.every(milliseconds, (cx) => …)`,
   * made in `init()`.
   *
   *     events: {
   *       async "tab.onClose"({ tab }) {
   *         await saveItem({ url: tab.url, title: tab.title });
   *       },
   *     },
   */
  export interface Events {
    /** Your tabs are back, and every data mod runs. Not again if this mod is added or saved later. */
    "browser.onStart"?(): void | Promise<void>;
    /** A tab opened. Not for tabs that come back when the browser starts. */
    "tab.onOpen"?(event: { tab: Tab, openedBy: Asker }): void | Promise<void>;
    /** Another tab came on screen. `previousTabId` may just have closed, or is `null`. */
    "tab.onShow"?(event: { tabId: string, previousTabId: string | null }): void | Promise<void>;
    /** A tab closed. `wasShown` says whether it was on screen. */
    "tab.onClose"?(event: { tab: Tab, closedBy: Asker, wasShown: boolean }): void | Promise<void>;
    /**
     * The browser unloaded a tab's page to save memory. Its `live` is `unloaded` now, and
     * the page loads again when the tab is shown: then `tab.onShow` and `page.onLoad` come.
     * Mods can't unload a tab, or keep one loaded. `settings.json` says when it happens.
     */
    "tab.onUnload"?(event: { tabId: string, because: "notShownForAWhile" | "memoryIsShort" | "tooManyLoaded" }): void | Promise<void>;
    /**
     * A link was clicked. `url`, `where`, `newHiddenTabKind` and `newTabIsLeftOutOfTabLists`
     * are what was decided. With `nowhere`, `url` is the link's own. `defaultWhere` is where the
     * website meant it to open: `newTab` for a link with `target="_blank"`.
     */
    "link.onPress"?(event: {
      tabId: string,
      url: string,
      modifiers: ModifierKey[],
      mouseButton: "left" | "middle",
      defaultWhere: "here" | "newTab",
      where: LinkPlace | "nowhere",
      /** The new tab's `hiddenTabKind`, if the decision gave it one. */
      newHiddenTabKind?: string,
      newTabIsLeftOutOfTabLists: boolean,
    }): void | Promise<void>;
    /**
     * A tab has another address than before. Also if the website changed it without loading
     * anything. Not if the tab shows a mod now, because that isn't a page.
     */
    "page.onNavigate"?(event: { tabId: string, url: string }): void | Promise<void>;
    /** A page has finished loading, which took `milliseconds`. `title` may be empty, and may change later. */
    "page.onLoad"?(event: { tabId: string, url: string, title: string, milliseconds: number }): void | Promise<void>;
    /**
     * A page couldn't load, its certificate can't be trusted, or the website answered with an
     * error and nothing to read. `problem` says why, in words for people. The tab then shows a
     * page of the browser that says why, at the address that failed.
     */
    "page.onLoadFail"?(event: { tabId: string, url: string, problem: string }): void | Promise<void>;
    /** A download has a place, and arrives there now. Not if you canceled the save dialog. */
    "download.onStart"?(event: { download: Download }): void | Promise<void>;
    /** A download is complete, and in its place. `bytes` is its size. */
    "download.onFinish"?(event: { download: Download }): void | Promise<void>;
    /** A download stopped because of a problem, which `problem` says in words for people. Not if you canceled it. */
    "download.onFail"?(event: { download: Download, problem: string }): void | Promise<void>;
  }
}
