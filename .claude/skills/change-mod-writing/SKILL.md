---
name: change-mod-writing
description: How to write or change a mod for the change-browse browser. Use when asked to change how the browser looks or behaves, such as its tab list, or to create, edit or debug a mod.
---

# Writing a change-browse mod

A mod is a folder of plain JavaScript that draws part of the browser. There is no build step, npm, JSX or Node, and no HTML or CSS.

## What works so far

- The browser loads one mod, `vertical-tabs`, the list of tabs on the left. A mod with any other name is not loaded yet.
- Saving a file does nothing until the browser is restarted.
- Nothing is saved when the browser quits: tabs, logins and mod state all go.

Not built yet: moving or resizing the panel, using a second mod, live reload, and replacing the shortcuts or the right-click menu. Where a mod sits will be set in `layout.json`, not in the mod's code. If a request needs one of these, say so. Don't work around it in Rust.

## Change a mod

1. Find the setup folder: `~/.config/change-browse/`, or the one given with `--config`.
2. If `mods/vertical-tabs/` isn't in it, copy the shipped one there: `mods/vertical-tabs/` in this repository, or `Contents/Resources/mods/` inside the app. Edit the copy. It is used instead of the shipped one.
3. Edit `main.js`.
4. Restart the browser and check the result. In this repository: `./run.sh [--config <folder>]`.

## Files

`mod.json` is required. The folder's name is the mod's ID.

```json
{ "type": "view", "entry": "main.js", "core": "1" }
```

`main.js` must `export default` a class that extends `View`. It can import the mod's own files, such as `./row.js`, but nothing from outside its folder.

```js
import { View, div } from "gpui-kit";
import { v_flex } from "gpui-base";
import { getOpenTabs, getShownTab, showTab } from "core/tabs";

export default class VerticalTabs extends View {
  init() {
    this.clicks = 0; // State lives on `this`.
  }

  render(cx) {
    const shownTab = getShownTab();
    return v_flex().id("tabs").size_full().overflow_y_scroll().p(8).gap(4)
      .child(`${this.clicks} clicks`)
      .children(getOpenTabs().map((tab) =>
        div().id(tab.id).px(8).py(4).truncate()
          .when(tab.id === shownTab?.id, (row) => row.font_bold())
          .child(tab.title || tab.url)
          .on_click((event, cx) => {
            this.clicks += 1;
            cx.notify(); // Draw again, because our own state changed.
            showTab(tab.id);
          })));
  }
}
```

- `div` and `svg` come from `gpui-kit`; `v_flex` and `h_flex` from `gpui-base`.
- Text is a plain string: `.child("Hello")`. Plain numbers are pixels.
- Give each row and anything clickable an `.id()`.
- For any other element or style, search `types/core.d.ts` in the setup folder. It is written at every start and matches the installed version. It is very large, so search it rather than reading it all.

## Tabs: `core/tabs`

| Function | Use it |
|---|---|
| `getOpenTabs()`, `getShownTab()` | Anywhere. `getShownTab()` is `null` if no tab is open. |
| `openTab(url)`, `showTab(id)`, `closeTab(id)` | In clicks and other events |
| `navigateTab(id, url)`, `reloadTab(id)` | In clicks and other events |
| `goBackInTab(id)`, `goForwardInTab(id)` | In clicks and other events |

A tab is `{ id, title, url, live, openedAt, lastViewedAt }`.

- `id` is text. `title` can be empty, so fall back to `url`.
- `live` is `"loading"` or `"ready"`.
- Times are milliseconds, like `Date.now()`. `lastViewedAt` is missing if the tab was never shown.
- Tabs come in the order they were opened.
- Addresses must be complete: `https://example.com`, not `example.com`.

## Rules

1. **`render()` only reads.** Changing a tab there is an error.
2. **Don't subscribe to tabs.** The mod draws again by itself when any tab changes. Call `cx.notify()` only after changing your own state on `this`.
3. **A change happens just after the click.** Reading tabs later in the same click still shows the old state.
4. **Returned tabs are copies.** Changing one does nothing.
5. **Keep `render()` fast.** It runs on every change, and a slow one freezes the whole window.
6. **No files, network or programs.** Mods can't use them.

## When something goes wrong

- Errors from loading or drawing appear in the mod's place and in the terminal, with the mod's name and usually the file and line.
- If your copy can't load, the shipped one runs instead, with the error above it. Seeing tabs doesn't prove that your copy works.
- Errors in clicks, and `console.log()`, appear only in the terminal.
