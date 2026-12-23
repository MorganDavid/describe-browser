---
name: change-mod-writing
description: How to write or change a mod for the change-browse browser, and where it goes in the window. Use when asked to change how the browser looks or behaves, such as its tab list, to move or resize parts of the window, or to create, edit or debug a mod.
---

# Writing a change-browse mod

A mod is a folder of plain JavaScript. A **view mod** draws part of the browser. A [**data mod**](#data-mods) keeps data for view mods, and draws nothing. There is no build step, npm, JSX or Node, and no HTML or CSS.

## What works so far

- The browser loads every mod named in `layout.json`. The shipped layout has two: `vertical-tabs`, the list of tabs on the left, and `address-bar`, above the page. Keep `address-bar` in a layout of your own, or there is nowhere to type an address.
- The shipped data mod `tab-organizer` remembers the order, folders and pins of tabs. Views read its `items` query and run its actions, such as `move`. To change how tabs look, change the view. To change where they belong, copy and change `tab-organizer`.
- The shipped data mod `history` remembers the pages you visited and the tabs you closed. Its query `visits({ search, limit })` finds pages, and its actions are `reopenLastClosedTab()` and `forget({ url })`.
- The shipped data mod `tab-opener` decides what opens in a new tab, and what typed text means. Its actions are `openNewTab` and `openTypedText({ text, tabId })`. To change the start page or the search engine, copy it and edit the addresses at the top of `main.js`. Cmd+T doesn't use it yet.
- Saving a mod or `layout.json` updates the window within a second. No page reloads.
- If what you saved is broken, the version before it stays on screen, with the error above it.
- A reloaded mod loses its state, such as anything kept on `this`.
- Tabs, logins and what data mods save are still there after a restart. What a view keeps on `this` isn't.

Not built yet: `props`, splitting the page area, and replacing the shortcuts. If a request needs one of these, say so. Don't work around it in Rust.

## Change a mod

1. Find the setup folder. If the folder you were started in has `types/core.d.ts`, it is that one, so don't change any other. Otherwise it is the one given with `--config`, or `~/.config/change-browse/`.
2. If `mods/vertical-tabs/` isn't in it, copy the shipped one there: `mods/vertical-tabs/` in this repository, or `Contents/Resources/mods/` inside the app. Edit the copy. It is used instead of the shipped one.
3. Edit `main.js`.
4. [Run `check`](#check-every-change), and fix what it reports until it exits with 0.
5. If you changed how something looks, [take a picture](#look-at-the-window) and look at it.
6. Tell the user what changed, and what you haven't tried, such as clicks. Don't restart the browser, open a second one, capture the screen or write Rust tests unless they ask.

You don't need the browser's Rust source to write a mod. If this guide and `types/core.d.ts` don't answer a question, say which one.

## Check every change

Run this after every change to a mod or to `layout.json`, without being asked:

```sh
browser=$(ps -axo comm= | grep -m1 'change-browse.app/Contents/MacOS/change-browse$')
"$browser" check --config <setup folder>
```

The first line finds the browser that is open. Leave `--config` out if the setup folder is `~/.config/change-browse/`.

It checks the types in all your mods, then loads what you saved and asks the browser what is wrong. You can run it straight after saving.

| Exit code | Means |
|---|---|
| 0 | No errors were found. There may be warnings, such as an unknown setting in `layout.json` |
| 1 | There are errors. Each names the file, and usually the line |
| 2 | Part of it was **not checked**, and it says which part and why. Don't report this as success |

- "The previous version is still running" means that your change isn't running.
- "Running now" lists the mods in the layout. If yours isn't there, add it to `layout.json`.
- Clicks and other events aren't tried. Their errors appear after someone has used the mod, so run it again then. You can [try actions yourself](#try-actions-without-clicking).
- Work that `init()` starts with `cx.spawn` may finish after `check` does. Run it again to see its errors.
- Messages from `console.log()` stay after a reload, so some may be from an older version.
- Misspelled theme colours aren't found, because `cx` has no type.
- `"$browser" config-problems` is the same without the types.
- If `$browser` is empty, the browser isn't open. Ask the user to open it. If `ps` isn't allowed, ask them for the path to the app.

## Look at the window

```sh
"$browser" shot <file.png> --config <setup folder>
```

This saves a picture of the window and prints its path. It loads what you saved first. Save it in a temporary folder, not in the setup folder.

- It works while the window is covered, and needs no permission to record the screen.
- The page's area is always blank. That isn't a mistake.
- If it fails, tell the user that you haven't seen the change.

## Try actions without clicking

Call the action from `init()` for a moment, look at the result with `check` and `shot`, then take the code out again:

```js
init(props, cx) {
  cx.spawn(async (cx) => {
    await runDataModAction("notes", "add", { text: "A test" });
  });
}
```

**This changes the user's real data, and runs again at every reload.** Only add things, delete exactly those afterwards, and tell the user.

## Choose the file to change

| Request | Change |
|---|---|
| Move, resize, hide or add a panel | `layout.json` |
| Change what is inside a panel | The mod |

A mod can't choose where its panel is. It can [show, hide and resize](#panels-corepanels) panels that are in `layout.json`.

## The layout

`layout.json` in the setup folder. Without one, the shipped layout is used: `layout.json` in this repository, or in the app's `Contents/Resources/`. Copy that to start.

```json
{ "row": [
  { "mod": "vertical-tabs", "size": 240 },
  { "pages": true }
] }
```

- `row` puts its entries side by side, and `column` puts them above each other. They can go inside each other.
- `mod` is the name of a mod's folder. `pages` is the web page. Use it once.
- Optional, on any entry: `size`, `min` and `max` in pixels along the row or column, `resizable` (`false` stops its edges being dragged), `hidden`, and `id`.
- Entries without a `size` share the space that is left. Usually only `pages` has none.
- A bar with a fixed height goes in a `column`, with `"resizable": false`:

  ```json
  { "column": [
    { "mod": "address-bar", "size": 40, "resizable": false },
    { "row": [ { "mod": "vertical-tabs", "size": 240 }, { "pages": true } ] }
  ] }
  ```

- `"floating": { "width": 560, "height": 360 }` on a `mod` draws it over the page instead of beside it. With `"hidden": true` it waits until a mod shows it.
- To use one mod twice, give one of them an `id`.
- The browser draws the line between panels, so don't add a border for that.
- It is plain JSON: no comments, and no comma after the last entry.

## Add a mod

1. Create `mods/<name>/` in the setup folder, with the two files below.
2. For a view mod, add `{ "mod": "<name>", "size": 200 }` to `layout.json`. After `pages` in a `row` is on the right. A [data mod](#data-mods) doesn't go in there.
3. [Run `check`](#check-every-change).

Write the mod first. Otherwise the window says that it isn't installed until you have.

## Files

`mod.json` is required. The folder's name is the mod's ID. This is for a view mod:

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
- If `init` needs `cx`, it is the second argument: `init(props, cx)`.
- For any other element or style, search `types/core.d.ts` in the setup folder. It is written at every start and matches the installed version. It is very large, so search it rather than reading it all.

## Text fields and buttons

```js
import { View } from "gpui-kit";
import { Button, h_flex, Input, InputState } from "gpui-base";
import { getShownTab, navigateTab, reloadTab } from "core/tabs";

export default class AddressField extends View {
  init() {
    this.lastUrl = "";
    this.field = InputState.new({ placeholder: "Address" });
    this.field.on("submit", (event, cx) => {
      const tab = getShownTab();
      const text = this.field.value().trim();
      if (tab && text) navigateTab(tab.id, this.addressFor(text));
    });
  }

  // People leave out "https://", or type something to search for.
  addressFor(text) {
    if (/^https?:\/\/[^\s/]/.test(text) && !/\s/.test(text)) return text;
    if (/^[^\s/:]+\.[^\s/:]+(\/\S*)?$/.test(text)) return `https://${text}`;
    return `https://duckduckgo.com/?q=${encodeURIComponent(text)}`;
  }

  render(cx) {
    const colors = cx.theme().colors;
    const tab = getShownTab();
    const url = tab?.url ?? "";
    if (url !== this.lastUrl) {
      this.lastUrl = url;
      this.field.set_value(url);
    }
    return h_flex().id("bar").size_full().items_center().px(8).gap(4)
      .child(Button.new("reload").size(28).tooltip("Reload").disabled(!tab)
        .child("↻").on_click(() => reloadTab(tab.id)))
      .child(Input.new(this.field).flex_1().h(28).px(10)
        .bg(colors.background).border_1().border_color(colors.border));
  }
}
```

- Make `InputState` in `init()`, never in `render()`. Keep it on `this`.
- `set_value()` is allowed in `render()`, and sends no event. Call it only when the value has changed, or it overwrites what is being typed.
- Events are `change`, `submit` (Enter), `focus` and `blur`. Read the text with `this.field.value()`.
- Typing doesn't draw the mod again. If `render()` uses the text, call `cx.notify()` on `change`.
- To tell whether someone has typed, compare `value()` with what you last set. Don't count `change` events.
- For other keys, such as Escape, put `.on_key_down((event, cx) => …)` on an element around the `Input`.
- For colours, use `cx.theme().colors`. The type `ColorToken` in `types/core.d.ts` lists them all. Panels are light grey, so `muted` and `accent` can hardly be seen on them. Use `background` with a `border` for fields, `border` behind a row under the mouse, `muted_foreground` for less important text, and `destructive` for errors.
- `Button`, `Input`, `Checkbox` and the others from `gpui-base` have no look of their own. Give them a size, a colour and a border. A `Checkbox` draws no tick either: `Checkbox.new(id).checked(isDone).on_change((isDone, cx) => …)`, with the tick as its child.
- For text with several lines, there is `TextareaState`.
- For text that should shrink to fit in a row, use `.flex_1().min_w_0().truncate()`. To wrap it instead, use `.whitespace_normal()` in place of `.truncate()`.
- For a menu, use `Popover.new(id).trigger(row).open(isOpen).on_open_change(…).content(menu)`. It may be larger than the panel: it is drawn above everything, also the page. Fill `content` only while it is open. `.mouse_button("right")` makes it a right-click menu. `renderWithMenu` in `vertical-tabs` is an example.
- For a list that scrolls below something that stays, use `.flex_1().min_h_0().overflow_y_scroll()` in a `v_flex().size_full()`.
- To look up a function in `types/core.d.ts`, search for its name with `<` or `(` after it, such as `grep -nE '\btruncate[<(]'`.

## Tabs: `core/tabs`

| Function | Use it |
|---|---|
| `getOpenTabs()`, `getShownTab()` | Anywhere. `getShownTab()` is `null` if no tab is open. |
| `openTab(url, options)` | In clicks and other events. Returns the `id` of the new tab. `{ show: false }` loads it in the background, and `{ openerId: id }` says which tab it came from. |
| `showTab(id, options)` | In clicks and other events. `{ focusPage: false }` leaves the keyboard where it is, such as in your text field. |
| `closeTab(id)`, `loadTab(id)` | In clicks and other events. `loadTab` loads a tab that is `none`, without showing it. |
| `navigateTab(id, url)`, `reloadTab(id)` | In clicks and other events |
| `goBackInTab(id)`, `goForwardInTab(id)` | In clicks and other events |

A tab is `{ id, title, url, live, openedAt, lastViewedAt, openerId }`.

- `id` is a GUID, and says nothing about the order. `title` can be empty, so fall back to `url`.
- `live` is `"none"`, `"loading"` or `"ready"`. `none` is a tab from before the browser was closed. Its page loads when it is shown, or with `loadTab`.
- Times are milliseconds, like `Date.now()`. `lastViewedAt` is missing if the tab was never shown.
- `openerId` is the tab it was opened from. It is missing if there is none, and after a restart.
- Tabs come in the order they were opened.
- Addresses must be complete: `https://example.com`, not `example.com`. Anything else is an error, so complete what people type first.
- An `id` that has gone does nothing. Text that was never an ID, such as a position in the list, is an error.

## Panels: `core/panels`

| Function | Use it |
|---|---|
| `getPanels()` | Anywhere. Each is `{ id, mod, isShown, isFloating, size }`. The `id` is the mod's name, unless `layout.json` says otherwise. |
| `showPanel(id, options)` | In clicks and other events. `{ focus: true }` puts the cursor in its first text field. |
| `hidePanel(id)` | In clicks and other events. The mod keeps running, with its state. |
| `resizePanel(id, size)` | In clicks and other events. Pixels along its row or column. |

They last until the browser quits or `layout.json` is saved. `examples/what-mods-can-ask-for` in this repository has a command palette that floats over the page.

## The page: `core/page`

| Function | Use it |
|---|---|
| `await findInPage(tabId, text, options)` | In clicks and other events. Shows the next match, and says whether there is one. Options: `backwards`, `caseSensitive`. |
| `setPageZoom(tabId, zoom)` | In clicks and other events. From 0.25 to 5, and 1 is normal. `tab.zoom` says what it is now. |

Mods can't read or change what is in a page.

## The menu bar, and doing something later

Only for data mods. `menuItems` adds to the menu "Mods" at the top of the screen. Each runs an action, without arguments:

```js
import { runActionLater } from "core/data";

const HOUR = 60 * 60 * 1000;

/** @satisfies {import("core/data").DataMod} */
const dataMod = {
  actions: { cleanUp },
  menuItems: { "Clean Up Now": "cleanUp" },
  events: { "browser.onStart": cleanUp },
};

export default dataMod;

function cleanUp() {
  runActionLater(HOUR, "cleanUp"); // First, so that a failure doesn't end it.
  // …
}
```

- `runActionLater(milliseconds, action, actionArguments)` works in actions and events. Asking again for the same action and arguments only moves it.
- To repeat something, wait at least a minute. Faster repeating is stopped.
- It is forgotten when the browser quits, so ask again in `browser.onStart`. That event doesn't happen for a mod that was just added: use the menu item once, or restart.

## More than the browser itself

Websites, files, the clipboard and notifications need the user's permission. Say what the mod needs in its `mod.json`, and nothing more:

```json
{ "type": "data", "entry": "main.js", "core": "1",
  "needs": ["network:api.github.com", "files:~/Documents/Notes", "notifications"] }
```

| `needs` | Then this works |
|---|---|
| `network:<host>` | `await fetch("https://<host>/…", { method, headers, body })`, as in a browser, without its cookies. Only exactly this host. It may take 30 seconds, and a data mod 10 |
| `files:<folder>` | `import { readFile, writeFile, readdir, mkdir, unlink } from "fs/promises"`, inside this folder. Use full paths: `process.env.HOME` is the home folder. Never the setup folder |
| `clipboard:read`, `clipboard:write` | `readClipboard()` and `writeClipboard(text)` from `core/clipboard` |
| `notifications` | `await showNotification({ title, text })` from `core/notifications` |

- **The window asks the user, and only they can allow it.** Until then the mod runs, and these fail with an error. Show that error, and tell the user to click **Allow**. `config-problems` lists what is waiting.
- The user is asked again if the mod needs more than before.
- A token or password never goes in a mod's code, because people share those. Ask the user to put it in a file in a folder that the mod may read.

## Data mods

Put data in a data mod when it belongs to the browser rather than to one panel, such as bookmarks. Several views can then show the same list. **A view's own small state stays on `this`**, such as whether a menu is open.

A data mod goes in `mods/<name>/` like any other, but not in `layout.json`. It starts with the browser, or as soon as you add it.

```json
{ "type": "data", "entry": "main.js", "core": "1" }
```

```js
import { deleteItem, getAllItems, saveItem } from "core/data";

/** @typedef {{ id: string, url: string, title: string }} Bookmark */

/** @satisfies {import("core/data").DataMod} */
const dataMod = {
  queries: {
    list: readBookmarks,
  },
  actions: {
    /** @param {{ url: string, title: string }} options */
    add: ({ url, title }) => saveItem({ url, title }),
    /** @param {{ id: string }} options */
    remove: ({ id }) => deleteItem(id),
  },
};

export default dataMod;

/** @returns {Promise<Bookmark[]>} */
async function readBookmarks() {
  return getAllItems();
}
```

- **Queries read, and actions change.** A query that changes something is a mistake. After each action, every query in use runs again by itself.
- Each takes one object with its arguments, or nothing. Arguments and results are plain data: no functions or classes.
- Both can be `async`. Actions run one at a time, so nothing else changes while one waits.
- **Write the comments above.** `check` uses them to find misspelled names and wrong arguments, also in the views. Without them, data is `any`.
- A data mod can import `core/data` and `core/tabs`, but not `gpui-kit`, `gpui-base` or another data mod.
- Throw an error only when something is broken. For an expected outcome, such as "already bookmarked", return a value that says so.
- A query or action that takes more than 10 seconds counts as frozen. So does code that runs for 5 seconds without an `await`.

### Save data

| Function | Does |
|---|---|
| `await saveItem(item)` | Saves an object, and returns it with its `id`. Without an `id` it is new. With one, it replaces what was saved, so include the fields that stay the same. |
| `await getItem(id)` | Returns it, or `null`. |
| `await getAllItems()` | Returns everything this data mod saved, oldest first. At most 10,000. To find something, filter this. |
| `await deleteItem(id)` | Deletes it. One that has gone is fine. |

- **Only actions and events can save or delete.** Always `await` it, or you won't hear that it failed.
- To change several items, pass them in one call: `saveItem([a, b])`. Then all are saved or none. `deleteItem` takes a list too.
- Only use an `id` that `saveItem()` returned, or a tab's `id` in a field such as `tabId`. Never sort by `id`; save a time or a position.
- Don't keep your own copy in a variable. Read it again in each query and action. That is fast, and the copy would be lost on a reload.
- If a mod has several kinds of item, give each a `type`, and filter by it.
- Saved data isn't in the setup folder, but in `~/Library/Application Support/dev.changebrowse.browser/`. Never change it there. Use actions.
- A mod can't read another mod's items. They belong to the mod's name, so a renamed mod starts empty.

**Saved items have no fixed shape, and old ones lack any field you add later.** Handle that yourself, and don't ask the user about migrations.

- **Fill in missing fields in the data mod**, in one function that every query uses: `({ colour: null, ...item })`. Then no view has to know which items are old.
- **Views must look right when a field is empty.** Show a default or nothing, never "undefined".
- **Only add fields.** Never rename one, or change what it means. Add a new one instead, and fill it in from the old one.
- **Keep fields you don't know** when you save an item: `saveItem({ ...item, colour })`.

### React to what happens

Add `events` beside `queries` and `actions`. Each runs when something happened, whether or not a view is open:

```js
/** @satisfies {import("core/data").DataMod} */
const dataMod = {
  events: {
    async "tab.onClose"({ tab, wasShown }) {
      await saveItem({ url: tab.url, title: tab.title });
    },
  },
};
```

| Event | When | Gets |
|---|---|---|
| `browser.onStart` | Once, when your tabs are back and all data mods run | nothing |
| `tab.onOpen` | A tab opened | `{ tab, openedBy }` |
| `tab.onShow` | Another tab came on screen | `{ tabId, previousTabId }` |
| `tab.onClose` | A tab closed | `{ tab, closedBy, wasShown }` |
| `link.onPress` | A link was clicked, and it is decided where it opens | `{ tabId, url, modifiers, mouseButton, where }` |
| `page.onNavigate` | A tab has another address than before, also if the website changed it without loading | `{ tabId, url }` |
| `page.onLoad` | A page has finished loading | `{ tabId, url, title, milliseconds }` |
| `page.onLoadFail` | A page couldn't load | `{ tabId, url, problem }` |

- `openedBy` and `closedBy` are the name of a mod, `"page"` or `"browser"`.
- `tab` is a copy from that moment, so it still has the title of a tab that has closed.
- An event may save, and change tabs, like an action. They take turns. What it returns is ignored.
- `await` everything. Once the event has finished, nothing can be saved or changed.
- Every data mod that lists an event gets it. Don't depend on the order.
- Tabs that come back when the browser starts send no `tab.onOpen`. Read `getOpenTabs()` for those.
- Other things may have happened by the time it runs. Check `getShownTab()` or `getOpenTabs()` before you change something.
- If mods set each other off again and again, the browser refuses the 16th step. An event that opens a tab for every opened tab is a mistake.
- A mod that is added or saved later doesn't get `browser.onStart`. To try it, restart the browser.
- `await wait(milliseconds)` from `core/data` pauses, for at most 9 seconds. Other actions and events of the mod wait meanwhile, and after 10 seconds in total it is stopped.
- There is no event for a title that changes. A query that reads tabs runs again when it does.

### Decide what happens

Add `decisions` when the browser should do something else than usual. It asks, waits at most 150 milliseconds, and goes on:

```js
/** @satisfies {import("core/data").DataMod} */
const dataMod = {
  decisions: {
    "link.onPressDecision"({ url, modifiers, defaultWhere }) {
      if (modifiers.includes("cmd")) return { where: "backgroundTab", url };
      if (url.includes("//www.reddit.com/")) {
        return { where: defaultWhere, url: url.replace("//www.", "//old.") };
      }
    },
  },
};
```

| Decision | Asks | Gets | Return |
|---|---|---|---|
| `link.onPressDecision` | Where does a clicked link open? | `{ tabId, url, modifiers, mouseButton, defaultWhere }` | `{ where, url }`, with `"here"`, `"newTab"` or `"backgroundTab"`, or `{ where: "nowhere" }` |
| `tab.onCloseDecision` | The tab on screen closes. Which one is next? | `{ closingTab }` | The `id` of an open tab |

- **Return nothing if your rule doesn't apply.** Then the next mod is asked: yours by name, then the shipped ones by name. `tab-organizer` has the rules for Cmd+click and for the next tab.
- **Always return `url`**, the same or another full address. Another one isn't asked about again.
- **A decision can't change anything.** To save something or open a tab, use the event that comes after it: `link.onPress` or `tab.onClose`.
- It may run while one of your actions waits, so don't expect that action to be done.
- A wrong, late or failed answer counts as no opinion, and `config-problems` lists it.

### Use one in a view

```js
import { readFromDataMod, runDataModAction } from "core/data";

// In render():
const { status, data, error } = readFromDataMod("bookmarks", "list");

// In a method that a click calls:
add(cx, tab) {
  cx.spawn(async (cx) => {
    try {
      await runDataModAction("bookmarks", "add", { url: tab.url, title: tab.title });
      this.message = "";
    } catch (error) {
      this.message = `Could not save: ${error.message}`;
    }
    cx.notify();
  });
}
```

- `readFromDataMod()` works only in `render()`, and never waits. The view draws again when the result changes.
- **Handle every `status`:** `loading` (no result yet), `ready`, `missing` (not installed) and `error`. `data` is the last result that worked, also after an error, or `null`.
- Say which fields you need once, in the query. Don't keep a copy of `data` on `this`.

### Never put heavy work in a view mod

Views draw on the thread that keeps the window moving, and always will. Data mods will get their own.

| Work | Where |
|---|---|
| Searching, sorting or grouping many things | A query |
| Reading or changing data that should stay | A query or an action |
| Choosing colours, sizes and text for what is on screen | The view |

Pass what was typed as an argument, such as `readFromDataMod("bookmarks", "search", { text })`, and let the query return only what is shown.

## Rules

1. **`render()` never changes tabs.** That is an error. Changing the mod's own state there, such as a field's text, is fine.
2. **Don't subscribe to tabs.** The mod draws again by itself when any tab changes. Call `cx.notify()` only after changing your own state on `this`.
3. **A change happens just after the click.** Reading tabs later in the same click still shows the old state.
4. **Returned tabs are copies.** Changing one does nothing.
5. **Keep `render()` fast.** It runs on every change, and a slow one freezes the whole window. One that takes 2 seconds is stopped, and so is a click that takes 5. The mod is started again once. If it freezes again, the shipped mod with the same name takes over until you save yours. If there is none, its panel stays empty until you fix it. Data mods are treated the same way.
6. **Put every `await` in a view mod inside `cx.spawn(async (cx) => …)`**, and use the `cx` it gives you. Anywhere else, an error after the `await` is lost, and the old `cx` no longer works.
7. **No files, network or programs.** Mods can't use them.

## When something goes wrong

- [Run `check`](#check-every-change). It has every error that the window shows, with the mod's name and usually the file and line.
- Errors from clicks stay in the list until the mod is reloaded.
- If your copy has never worked since the browser was opened, the shipped one runs instead. Seeing tabs doesn't prove that your copy works.
- If `layout.json` has a mistake, all of it is refused. Settings the browser doesn't know are ignored, with a warning from `check`.
- `console.log()` messages are at the end of what `check` prints, and in the terminal the browser was started from.
