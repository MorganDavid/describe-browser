declare module "core/actions" {
  // For view mods and data mods.

  /** The browser lists what every installed mod can do here, in `actions.d.ts`. */
  export interface ActionsOfInstalledMods {}

  /** What the browser gives to every view mod. Each works on the panel of that mod. */
  interface ActionsForPanels {
    /** Opens its floating panel. It needs a place in `floating` in `layout.json`. */
    openFloatingPanel(): void;
    /** These three need a place in a `row` or `column`. Its view and its size are kept. */
    showPanel(): void;
    hidePanel(): void;
    showOrHidePanel(): void;
  }

  /**
   * Most are about the tab on screen, and do nothing without one. The two that clear are
   * for every website, and `makeDefaultBrowser` is for the app.
   */
  interface ActionsOfTheBrowser {
    closeShownTab(): void;
    goBack(): void;
    goForward(): void;
    reloadPage(): void;
    zoomIn(): void;
    zoomOut(): void;
    resetZoom(): void;
    /**
     * Opens the passwords of macOS on the login field that the user is in, or else on the
     * first password field of the page. macOS fills in what the user picks, and no mod hears
     * of it. Needs macOS 27.
     */
    openNativePasswordManager(): void;
    /**
     * Removes all cookies, so the user is logged out everywhere. Other website data stays.
     * Doesn't ask first: a mod that offers it should. Done when it is gone.
     */
    clearCookies(): void;
    /**
     * Removes everything that websites keep: cookies, local storage, IndexedDB, caches and
     * service workers. What site mods keep stays. Doesn't ask first: a mod that offers it
     * should. Done when it is gone.
     */
    clearSiteData(): void;
    /**
     * Asks macOS to make Describe the default web browser. macOS asks the user first, in a
     * dialog of its own. Done when they have chosen, also if they keep their browser. Fails
     * only if macOS can't, such as when the browser doesn't run from Describe.app.
     */
    makeDefaultBrowser(): void;
  }

  export type ActionsOfDataMod<DataMod> = DataMod extends { actions: infer Actions } ? Actions : {};
  /** What an action of a view returns isn't passed on. */
  export type ActionsOfViewMod<ViewMod> = ActionsForPanels &
    (ViewMod extends abstract new (...given: any) => { actions: infer Actions }
      ? {
          [Name in keyof Actions]: Actions[Name] extends (...given: infer Given) => any
            ? (...given: Given) => void
            : never;
        }
      : {});

  type ActionsByOwner = ActionsOfInstalledMods & { browser: ActionsOfTheBrowser };
  type Owner = keyof ActionsByOwner & string;

  /** Such as `"history.reopenLastClosedTab"`: the mod, or `browser`, a dot and the action. */
  export type ActionName = {
    [Mod in Owner]: `${Mod}.${keyof ActionsByOwner[Mod] & string}`;
  }[Owner];
  type ActionCalled<Name extends ActionName> = {
    [Mod in Owner]: Name extends `${Mod}.${infer Action}`
      ? Action extends keyof ActionsByOwner[Mod]
        ? ActionsByOwner[Mod][Action]
        : never
      : never;
  }[Owner];
  type ArgumentsOf<Called> = Called extends (...given: infer Given) => any ? Given : never;
  type ResultOf<Called> = Called extends (...given: any) => infer Result ? Awaited<Result> : never;

  /**
   * Runs any action that there is, by the name that it has in `shortcuts.json`: one of a
   * data mod, of a view mod, of a panel or of the browser. Works in clicks and other events,
   * but not while drawing.
   *
   * Write the whole name as text, so that `check` can look for it. Running an action of a hidden
   * panel shows it first. A closed floating panel must be opened first with its `openFloatingPanel`,
   * or the others fail. Two actions must not run each other: the browser stops loops.
   *
   * The promise has what an action of a data mod returned, and nothing for the others. It
   * fails if the action does.
   *
   * A data mod can use it in an action or event, and must `await` it there. It can't run its own
   * actions: call the function.
   *
   * A view mod has actions of its own for what is on screen. They are arrow functions, so that
   * `this` works, and get one object or nothing. If it can be left out, it has a default:
   *
   *     actions = {
   *       focusNote: () => this.field.focus(),
   *       showNext: ({ by = 1 } = {}) => this.move(by),
   *     };
   *
   * They can't have the names that the browser gives to every view mod, such as `showPanel`.
   */
  export function runAction<Name extends ActionName>(
    action: Name,
    ...actionArguments: ArgumentsOf<ActionCalled<Name>>
  ): Promise<ResultOf<ActionCalled<Name>>>;
}
