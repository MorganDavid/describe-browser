declare module "core/actions" {
  // For view mods only.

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

  /** Each is about the tab on screen, and does nothing without one. */
  interface ActionsOfTheBrowser {
    closeShownTab(): void;
    goBack(): void;
    goForward(): void;
    reloadPage(): void;
    zoomIn(): void;
    zoomOut(): void;
    resetZoom(): void;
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
   * The promise has what an action of a data mod returned, and nothing for the others. It
   * fails if the action does.
   */
  export function runAction<Name extends ActionName>(
    action: Name,
    ...actionArguments: ArgumentsOf<ActionCalled<Name>>
  ): Promise<ResultOf<ActionCalled<Name>>>;
}
