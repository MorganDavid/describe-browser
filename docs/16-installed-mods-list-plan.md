# 16. Your own menu items, floating panels, and a list of your mods: plan

Written on 14 December 2026. The titles and descriptions are written. Nothing else is built yet. The [open decisions](#decisions) are yours.

**The goal: you choose "Show All Mods…" in the menu Mods, and a box over the page lists every installed mod and what it does.** That takes three things, and the first two are useful for much more:

1. **Menu items** that `layout.json` defines. Each runs an action, like a [shortcut](15-shortcuts-plan.md) does.
2. **Floating panels**: any view mod, drawn over the page when an action opens it.
3. **The list of mods**, an ordinary view mod that you can replace.

## Progress

| Step | Size | Status |
|---|---|---|
| 1. A title and description in every `mod.json` | S | **Done**, also in `test-config/` and `examples/` |
| 2. [Menu items that run actions](#step-2-menu-items-that-run-actions-s) | S | **Done** |
| 3. [Floating panels](#step-3-floating-panels-m) | M | **Done** |
| 4. [The list of mods](#step-4-the-list-of-mods-s) | S | **Done** |

## One system

**Every floating panel is the same box, with the same bar at the top to close it.** A search box like Arc's Cmd+T is a small one, and the list of mods is a larger one. Only the mod inside and the size differ.

It is drawn inside the browser window. It isn't a macOS window of its own, so you can't drag it outside the browser.

**We call it a floating panel, not a popover**, because mods already have a `Popover`: the small menu beside a button.

## What you write

In `layout.json`, beside the `row` that is there now:

```json
{
  "row": [ … ],
  "floating": [
    { "mod": "installed-mods-list", "width": 440, "height": 520 },
    { "mod": "search-box", "width": 640, "height": 100 }
  ],
  "menu": {
    "tabs": [
      { "title": "New Tab", "action": "tab-opener.openNewTab" },
      { "title": "Close Tab", "action": "browser.closeShownTab" },
      { "title": "Reopen Closed Tab", "action": "history.reopenLastClosedTab" },
      { "title": "Open GitHub", "action": "tab-opener.openTypedText", "arguments": { "text": "github.com" } }
    ],
    "mods": [
      { "title": "Show All Mods…", "action": "installed-mods-list.openFloatingPanel" }
    ]
  }
}
```

- **`floating` and `menu` may be left out**, so old files keep working.
- **A floating panel needs a `width` and a `height`**, in pixels.
- **Any view mod can float.** Move its line from a `row` to `floating`, and nothing in the mod changes. It can also be in both. Then there are two, each with its own state.
- **Your `layout.json` replaces the whole shipped one**, as today. So a file of your own has no "Show All Mods…" until you add the lines.

## Menu items

**There are four menus, and they are fixed.** `layout.json` fills two of them, and can't add, rename or move a menu:

| Menu | What is in it |
|---|---|
| **change-browse** | Quit. macOS always shows this menu first, with the app's name |
| **Edit** | Cut, copy, paste and select all, as today. Nothing can be added |
| **Tabs** | Your items from `"tabs"`. Without any, the menu isn't there |
| **Mods** | Always first, "How to Modify Your Browser…". Then your items from `"mods"`. Below them, always, "Restart Without Your Mods", which moves here from the first menu |

```text
 change-browse   Edit   Tabs   Mods
                              ┌─────────────────────────────┐
                              │ How to Modify Your Browser… │  always there
                              ├─────────────────────────────┤
                              │ Show All Mods…              │  from layout.json
                              ├─────────────────────────────┤
                              │ Restart Without Your Mods   │  always there
                              └─────────────────────────────┘
```

| | Rule |
|---|---|
| **The fixed items** | No layout can remove, rename or move them. They are the way back when a mod is broken |
| **What an item does** | It runs one action, written as in `shortcuts.json`: of the browser, a data mod or a view mod, with `arguments` if it needs them. Never JavaScript in the layout |
| **An action that doesn't exist**, or needs arguments that aren't there | The item is grey, and the window says why. It works as soon as the action does |
| **An action that fails** | The window says which item and why, until it works or you save the layout |
| **Another menu**, such as `"history"` | Is ignored, with a warning, like other settings that the browser doesn't know |
| **An item without a title or an action** | A mistake in the layout. All of it is refused and the one before stays, as today |
| **Saving the layout** | Changes the menu at once |
| **Restart Without Your Mods** | Uses the shipped layout, so also the shipped menu |

**Not now:** menus of your own, submenus, separators, ticks, and showing an item's key beside it.

## Floating panels

```text
┌─ Open ──────────────────────── × ┐  the bar, drawn by the browser
│ ┌──────────────────────────────┐ │
│ │ Search, or type an address   │ │  the mod
│ └──────────────────────────────┘ │
└──────────────────────────────────┘
```

- **The bar at the top has the mod's title and ×.** The browser draws it, not the mod, so you can close a panel whose mod is broken.
- **It is the [shared panel header](#one-header-for-floating-and-docked-panels)**, which panes will have too.
- **It is in the middle of the window**, with a border and a shadow, and never larger than the window.
- **×, Escape or a click outside closes it.** That click does nothing else, so it can't press a link.
- **One at a time.** Opening another closes the first. Opening the one that is open only gives it the keyboard.
- **The first text field gets the keyboard.** When the panel closes, the keyboard goes back to where it was, unless the mod just opened or showed a tab.
- **It starts clean each time**, without what you typed before. Anything that must stay belongs in a data mod.
- **The mod can close it**, with `closeFloatingPanel()` from `core/panel`. In an ordinary panel that does nothing, so the same mod works in both places.
- **If the mod is broken**, the panel still opens, says why, and can be closed.

**Why does it open at once?** It is started with the layout, like a hidden panel today. When it closes, that one is thrown away and a fresh one waits. So `check` also finds its mistakes before anyone opens it.

### One header for floating and docked panels

It follows the panes in the ["changr" design](https://claude.ai/artifact/VRBY2E5jYuMHFMvHVYN4WX), in "Split view" and "Design language". A pane in a split is a docked panel. **Both headers are made from the same parts**, so they can't drift apart:

| Part | From the design | Floating, now | Docked, later |
|---|---|---|---|
| **Strip** | 44 high, 2 between things, a thin line below, on `background` | Yes | Yes |
| **Buttons** | 36 × 36, icon of 18, corners of 8. That is our `IconButton` as it is | Close | Copy link, split right, split down, expand, close |
| **Start** | A handle of 32 × 32 to drag the pane, then the site's icon of 14 | The mod's title, in the theme's font, semibold. **Ours: the design has no floating panel** | Handle and icon |
| **Box around it** | Corners of 12 and a small shadow. The active pane has a ring of 2 in the bright colour | Corners of 12, a thin border and a larger shadow, because it is above the page | As in the design |

- **They live with the other styled components**, in a new file `panel_header.rs`, with each size in one place. Colours come from the theme, so dark works too.
- **`IconButton` gets one drawing function in Rust.** Today only mods can use that button. Afterwards the browser's own × is the same one.
- **Now: the strip, the button and the floating header.** It doesn't have to match to the pixel yet.
- **Later, with split view: the docked header.** [Interface](05-ui.md#panes-and-splits) makes it a mod, `pane-header`. So the same parts then also go into `core/ui`. Nothing needs that before.

### Opening one is an action

**Every mod in `floating` gets the action `openFloatingPanel`.** So a menu item, a key and a button all open it the same way:

| From | How |
|---|---|
| The menu | `{ "title": "Show All Mods…", "action": "installed-mods-list.openFloatingPanel" }` |
| A key, in `shortcuts.json` | `"cmd-shift-m": "installed-mods-list.openFloatingPanel"` |
| A button in another mod | [`runAction("installed-mods-list.openFloatingPanel")`](15-shortcuts-plan.md#actions-from-view-mods) |
| Cmd+P, later | It is in the list of all actions, like any other |

**The browser adds this action, not the mod.** A view mod's own actions run only while it is on screen, so a closed panel can't open itself. It also means that any view mod can float without a change, and that a broken one still opens and says why.

- It exists only for mods in `floating`. For others, the error says to add the mod there.
- If a mod has an action of its own with this name, the browser's is used, and `check` says so.
- If a mod floats twice, the first in `layout.json` opens, as with other actions.

### Arc's Cmd+T

**Built since then**, as [`mods/search-box`](../mods/search-box/main.js). It has no suggestions while you type.

This plan makes the search box possible, and tests it with a small one in `test-config/`. With that, Cmd+T is one line in `shortcuts.json`: `"cmd-t": "search-box.openFloatingPanel"`. What is missing for a real one is the mod itself.

## The list of mods

```text
┌─ Mods ───────────────────────────── × ┐
│ VIEW MODS · draw parts of the window  │
│ Address bar                           │
│ Shows the address of the page, and …  │
│ Vertical tabs                         │
│ The list of your open tabs, with …    │
│                                       │
│ DATA MODS · remember and decide       │
│ History                               │
│ Remembers the pages you visited, …    │
│                                       │
│ SITE MODS · change websites           │
│ Hide the text                         │
│ Adds a button to example.com that …   │
└───────────────────────────────────────┘
```

- **Every installed mod, of all three types**, yours and the shipped ones, also those that no panel shows.
- **In three groups, by type**: view, data and site mods, each with a few words on what that type does. A group without mods isn't there.
- **One row for each ID**, by title within its group. The list scrolls.
- **It only shows.** Turning mods on and off, settings and removing aren't part of this.
- **It follows your files**, within a second.

### `mod.json`

| | Rule |
|---|---|
| **No title or description** | Allowed, so mods you already have keep working. The list then shows the folder's name, or only the title |
| **Not text**, such as `"title": 5` | An error, like any other mistake in `mod.json` |
| **Two copies of a mod** | The text of the first one whose `mod.json` can be read, yours before the shipped one. If your code is broken and the shipped copy runs, the list still shows your text |
| **No `mod.json` that can be read** | The mod stays in the list under its folder's name, in a last group, "Can't be read", because nobody knows its type. The window already says what is wrong |
| **Site mods** | The same two fields. `name` in `manifest.json` isn't used, because other people's extensions often have a code there |

### What mods can use

```ts
// core/mods, for view mods only, like core/theme
export interface InstalledMod {
  /** The name of its folder. */
  readonly id: string;
  /** The folder's name if its `mod.json` has none. */
  readonly title: string;
  /** Empty if its `mod.json` has none. */
  readonly description: string;
  /** `null` if its `mod.json` can't be read. */
  readonly type: "view" | "data" | "site" | null;
}
/** Every installed mod, by title. Your view draws again by itself when this changes. */
export function getInstalledMods(): readonly InstalledMod[];
```

## How it works

```mermaid
flowchart LR
    file["layout.json"] --> reload["Live reload"]
    reload -->|"layout"| layout["Layout"]
    reload -->|"menu items"| menu["Menu bar (new)"]
    menu -->|"run this action"| actions["Actions"]
    keys["Shortcuts"] -->|"run this action"| actions
    actions -->|"history.…"| datamods["Data mods"]
    actions -->|"….openFloatingPanel"| layout
    reload -->|"ID, title, description, type"| installed["Installed mods (new)"]
    installed --> api["Core API"]
    api -->|"getInstalledMods()"| view["installed-mods-list"]
    view -->|"closeFloatingPanel()"| api
    api -->|"close"| layout
```

| Box | What changes at its edge |
|---|---|
| **Menu bar** (`src/menu_bar.rs`), **new** | The only box that sets the macOS menus. Takes your items for Tabs and Mods, always adds the fixed ones, and says which item was chosen. The code for the fixed ones moves here from `src/main.rs` |
| Actions (`src/actions.rs`, from the [shortcuts plan](15-shortcuts-plan.md)) | Also knows `openFloatingPanel`, and asks the layout to open the panel. The menu bar uses it just as Shortcuts does |
| **Installed mods** (`src/installed_mods.rs`), **new** | Remembers the list, because `render()` must not read files. Announces a change only if something is different |
| Layout | Reads `floating` and `menu`, draws the open floating panel, and has `open_floating_panel(ID)` and `close_floating_panel()`. Says when one closed, so that a fresh one is made |
| Live reload | Hands over the menu items and the list of mods, and fills floating panels like others, with their title. Makes a fresh one after each closing |
| Styled components | Also used by the layout, not only by mods: it draws the panel header, with its title and what × does |
| Mod finder | Reads `title` and `description`. New: `describe_installed_mods()` |
| Mod runtime | The calling mod also knows which panel it is in, so that only a floating one can close itself |
| Core API | `core/mods` and `core/panel`, for view mods |
| Change notifier | A new key, `InstalledMods`. Data mods ignore it, as they do the theme |
| Problem list | Can hold problems about the menu |

## Steps

### Step 2: menu items that run actions (S)

- The box Menu bar, and `menu` in `src/layout/layout_file.rs`. Finding and running the action is what the box Actions does already.
- GPUI can replace its menus while the app runs, and an item can carry which one it is. **Try first** whether grey items work while a page has the keyboard.

| Checklist step | You see |
|---|---|
| `add_a_menu_item_of_your_own` | A new line in `layout.json` is in the menu when you save it, and reopens a closed tab |
| `a_wrong_menu_item_is_explained` | With a misspelled action, the item is grey and the window says why. The fixed items are still there |

### Step 3: floating panels (M)

**Try these first, on a real page**, because the rest depends on them:

| Question | If not |
|---|---|
| Do clicks and typing reach the panel, and not the page under it? A mod's `Popover` uses the same layer, but nobody has tried it above a live page | Cover the page with a picture of itself while a panel is open |
| Does the first text field get the keyboard by itself? Text fields can be reached with Tab, so GPUI can find the first one | The mod calls `focus()` itself, which the shortcuts plan added |

Then `floating`, the [shared header](#one-header-for-floating-and-docked-panels) with the `title` from `mod.json`, the action `openFloatingPanel`, and `closeFloatingPanel()`. In `test-config/`, a `pretend-search-box`: one text field that opens what you type in a new tab and closes itself.

| Checklist step | You see |
|---|---|
| `open_a_box_over_the_page` | The theme switch, also in the sidebar, opens as a box from the menu. Escape, × and a click outside each close it |
| `type_in_a_floating_panel` | You can type at once. Enter opens the page and the panel is gone. Opened again, it is empty |
| `the_floating_header_fits_the_theme` | The header has the title and ×, and follows when you switch between light and dark |
| `a_broken_floating_panel_can_be_closed` | It says what is wrong, and × closes it |

### Step 4: the list of mods (S)

- `description` in the mod finder, the box Installed mods, and `core/mods`.
- `mods/installed-mods-list/`, and its two lines in `layout.json` and `test-config/layout.json`.
- Unit tests: missing fields, a broken `mod.json`, your copy over the shipped one, and only the shipped ones after **Restart Without Your Mods**.

| Checklist step | You see |
|---|---|
| `the_list_of_mods_follows_your_files` | Change the title of `hide-text`, then move its folder away and back. The open list follows each time |

**In every step:** update [the map](architecture.html), and the [guide for mods](../.claude/skills/change-mod-writing/SKILL.md), which is how your agent knows. It will also say to always write a title and description. Each checklist step has a test of the same name.

**Done when** all of that works, and an agent with only a setup folder and the guide can do "add a menu item that shows my bookmarks in a box" in one try.

## Beside the other plans

- **[Shortcuts](15-shortcuts-plan.md) is built and on `main`.** Steps 2 and 3 here use its box Actions.
- **[Site mods](13-site-mods-plan.md)**, where another agent works: this plan doesn't touch `src/site_mods.rs`, `src/web.rs` or their folders. Both may change the mod finder, live reload, `src/connect_boxes.rs`, the guide and the map. So start when that agent has committed, and commit after each step.

## Decisions

| Question | Suggestion |
|---|---|
| Which menus are there? | **Decided: Tabs, Mods and the Edit that is there now**, beside the one that macOS always shows. They are fixed |
| Where is "Restart Without Your Mods"? | **In Mods**, because people will look there. It stays fixed |
| What is in Tabs at first? | **New Tab, Close Tab and Reopen Closed Tab.** All three actions exist |
| One system for the search box and the list? | **Decided: yes.** One box, with a bar at the top to close it |
| How is a panel opened? | **Decided: by an action**, so that the menu, keys and later buttons do the same. Suggestion: the browser gives `openFloatingPanel` to every mod in `floating` |
| Does a floating panel start clean each time? | **Yes.** Otherwise a search box still has the last text in it |
| Does this plan ship a real search box for Cmd+T? | **No, only the test one.** It needs requirements, such as what it suggests while you type |
| Is the list of mods also in the sidebar? | **No, only in the box.** You can add it there with one line |
| How is the list arranged? | **Decided: by type**, then by title. The mod does the grouping, so your own copy can do it differently |
| How does the header look? | **Decided: like the panes in the "changr" design**, from parts that floating and docked headers share. Docked comes with split view |
