declare module "core/data" {
  type Tab = import("core/tabs").Tab;
  /** The name of a mod, `"page"` for a website, or `"browser"` for a shortcut or the browser itself. */
  type Asker = "page" | "browser" | (string & {});

  /**
   * What can happen. Each gets one object, and what it returns is ignored. A tab is a
   * copy from that moment, so it has the title of a tab that has closed.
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
    /** A link was clicked. `url` and `where` are what was decided. With `nowhere`, `url` is the link's own. */
    "link.onPress"?(event: {
      tabId: string,
      url: string,
      modifiers: ModifierKey[],
      mouseButton: "left" | "middle",
      where: LinkPlace | "nowhere",
    }): void | Promise<void>;
    /**
     * A tab has another address than before. Also if the website changed it without loading
     * anything. Not if the tab shows a mod now, because that isn't a page.
     */
    "page.onNavigate"?(event: { tabId: string, url: string }): void | Promise<void>;
    /** A page has finished loading, which took `milliseconds`. `title` may be empty, and may change later. */
    "page.onLoad"?(event: { tabId: string, url: string, title: string, milliseconds: number }): void | Promise<void>;
    /** A page couldn't load. `problem` says why, in words for people. */
    "page.onLoadFail"?(event: { tabId: string, url: string, problem: string }): void | Promise<void>;
  }
}
