# 7. Core mods

After the [MVP](10-mvp.md), which has only `vertical-tabs`, the browser needs four mods to be useful: **`vertical-tabs`**, which lists your tabs, **`tab-organizer`**, which remembers how they are arranged, **`address-bar`**, because without it you can't go anywhere, and **`pane-header`**, for when you split the window.

The window isn't a mod. The core's [layout](05-ui.md#the-layout) decides where each mod and page goes.

"Core mod" means shipped with the browser. They use the same API as any other mod, and you can replace them.

## The first four

```mermaid
flowchart TB
    subgraph screen["What you see"]
        vt["vertical-tabs"]
        ab["address-bar"]
        ph["pane-header"]
    end
    subgraph behind["Data mod: no view"]
        org["tab-organizer"]
    end
    core["Core: tabs, panes, pages, layout"]

    ab -->|"open, navigate"| core
    vt -->|"items, move"| org
    vt -->|"show, close"| core
    ph -->|"split, close"| core
    org -->|"which tabs exist?"| core
```

| Mod | Type | Does | Commands |
|---|---|---|---|
| **`tab-organizer`** | Data | Keeps lists, folders, pins and order; decides which list new tabs go in | All its actions, such as `tab-organizer.move` and `tab-organizer.nextTab` |
| **`vertical-tabs`** | View | Draws one list as rows, with dragging, closing and renaming | None |
| **`address-bar`** | View | Shows and edits the address; decides whether text is an address or a search | `address-bar.focus`, `address-bar.new-tab` |
| **`pane-header`** | View, once per pane | Shows a pane's title, with split and close buttons, when there is more than one pane | `pane-header.split`, `pane-header.close` |

Hiding the sidebar is `vertical-tabs.showOrHidePanel`, on Cmd+S and, in the template `vertical-tabs`, on a button beside the buttons of the window. The browser gives that action to every mod in a row or column, and `showPanel` and `hidePanel` too. The pages themselves are drawn by the core.

### First launch

```mermaid
sequenceDiagram
    participant Core
    participant Org as tab-organizer
    participant VT as vertical-tabs
    participant AB as address-bar

    Core->>Core: Create core.db, a profile, a window and one empty pane
    Core->>Org: Start data mods
    Org->>Org: Create the default list, "main"
    Core->>Core: Read the shipped layout
    Core->>VT: Start it in its panel
    Core->>AB: Start it in its panel
    Core->>AB: No tabs yet, so focus the address field
    Note over AB: You type an address or a search
    AB->>Core: openTab(...) in the active pane
```

Defaults shipped with the app: a sidebar, an address bar above the page, no tabs along the top, a search engine setting, and the usual shortcuts (new tab, close tab, reopen, address field, next and previous tab). If a mod fails, its place shows the error. If that leaves you no way to open a page, the recovery screen appears.

### What happens when you click a tab

```mermaid
sequenceDiagram
    actor You
    participant VT as vertical-tabs
    participant Core
    participant Layout as Layout (core)
    participant WebKit

    You->>VT: Click a row
    VT->>Core: showTab(id)
    Core->>Core: Put the tab in the active pane, update lastViewedAt
    Core->>WebKit: Wake or create the page if needed
    Core-->>Layout: The pane's tab changed
    Layout->>Layout: Draw the new tab's page
    Core-->>VT: lastViewedAt changed, so the star disappears
```

Mods never talk to each other here. The address bar hears about the new tab in the same way, so either can be replaced alone.

## What `tab-organizer` offers

**Built so far**, in `mods/tab-organizer/main.js`:

| Query or action | Does |
|---|---|
| `items()` | Every open tab and every folder, in one flat list, in order. Pinned tabs come first. The tabs of a folder come straight after it |
| `move({ id, after, folder })` | Puts a tab or folder straight after another, or first without `after`. With `folder`, the tab goes in there |
| `createFolder({ name })` | Returns the ID of the new folder, which goes before everything that isn't pinned |
| `renameFolder({ id, name })` | |
| `removeFolder({ id })` | Its tabs take its place, and never close |
| `setPinned({ tabId, on })` | A pinned tab leaves its folder |

```ts
type Item =
  | { type: "tab"; id: string; folder: string | null; pinned: boolean }
  | { type: "folder"; id: string; name: string };
```

Views use it like any data mod:

```js
const { data } = readFromDataMod("tab-organizer", "items");                  // while drawing
runAction("tab-organizer.setPinned", { tabId, on: true });                   // in a click
```

Each item names its folder, so a view can indent or hide it. Titles aren't in it, because the browser owns them: a view gets those from `getOpenTabs()`.

**Planned:** more than one list (`lists()`, and `list` in `items` and `move`), folders in folders, `setName` for tabs, `nextTab` and `previousTab`, and `attach` and `detach`, with which a view says that it shows a list. `attach` keeps tabs from disappearing. If `assign` sends a tab to the list `google` but no view shows it, the tab organizer returns it in the default list until one does. A collapsed sidebar still counts as showing its list.

### It works for any direction

`tab-organizer` **must never know whether tabs are shown vertically, horizontally or in some other way**. It is a core mod, and any view should be able to use it.

| `tab-organizer` decides | The view decides |
|---|---|
| Which tabs exist in a list, and their order | Rows, columns or anything else |
| Which folder a tab is in, and what is pinned | How a folder or a pinned tab looks, and whether the folder is open |
| What "next" and "previous" mean: later or earlier in the order | Which keys or swipes do that |

- Say `after`, `next` and `previous`. Never say above, below, left, right, row, column, width or height.
- Name lists after what is in them, such as `main` or `google`, never after where they are, such as `side` or `top`.
- Two views may show the same list, one vertical and one horizontal. A move in one shows in both.
- Replacing `vertical-tabs` with `horizontal-tabs` keeps every order, folder and pin.

## The next mods

```mermaid
flowchart LR
    subgraph data["Data mods"]
        org["tab-organizer"]
        bm["bookmarks"]
        hist["history"]
        dd["downloads"]
    end
    subgraph views["View mods"]
        bp["bookmarks-panel"]
        vt["vertical-tabs"]
        ht["horizontal-tabs"]
        ab["address-bar"]
        pal["command-palette"]
        dl["downloads-list"]
    end
    org --> vt
    org --> ht
    bm --> bp
    dd --> dl
    org -.->|"suggest"| ab
    bm -.->|"suggest"| ab
    hist -.->|"suggest"| ab
    org -.->|"suggest"| pal
    bm -.->|"suggest"| pal
    hist -.->|"suggest"| pal
```

Arrows show data flowing from data mods to views. Solid means the view is of little use without it; dotted means it simply adds results. Nothing crashes if any of them is off. `downloads-list` gets running downloads from the core directly, and those that ended from `downloads`. See [the downloads plan](20-downloads-plan.md).

No data mod points to another. That is [the rule](04-storage-and-data-mods.md#the-three-rules) that keeps this simple.

| Order | Mod | Why at this point |
|---|---|---|
| 5 | `horizontal-tabs` | Proves two views can share one order, and dragging between mods |
| 6 | `bookmarks` and `bookmarks-panel` | Proves a data mod with a separate view |
| 7 | `command-palette` | Proves overlays and commands |
| 8 | `toasts` | Draws the notices other mods send |
| 9 | `history` | Proves events and large storage |
| 10 | `downloads`, `find-in-page`, `settings` | Everyday needs |

The address bar and palette call `useDatamods("suggest", { text })`, which asks every data mod that has a `suggest` query. A new data mod appears there without changing either view.

## How your example requests map to mods

| Request | File the agent edits |
|---|---|
| "More spacing between tabs" | `vertical-tabs/main.js` |
| "Star tabs I haven't read today" | `vertical-tabs/main.js` |
| "Put the address bar at the bottom" | `layout.json` |
| "Notion links go in a subfolder" | `tab-organizer/assign.js` |
| "Vertical and horizontal tabs, only Google results on top" | `tab-organizer/assign.js`, and `layout.json` to place `horizontal-tabs` |
| "Show bookmarks under my tabs" | `layout.json`, to place `bookmarks-panel` |
| "Archive tabs after 12 hours" | `tab-organizer/main.js`, which knows what is pinned |
| "Show time spent on each site" | A new data mod, and a view to draw it |

Requests about **where a tab belongs** go to `tab-organizer`. Requests to **remember something new** need a data mod. Requests about **how things look** go to a view. Requests about **where a panel goes, or its size** go to `layout.json`. The agent guide should begin with that rule.

## Recovery screen

The recovery screen is part of the core and contains no JavaScript. The few other things the core draws are listed in [Architecture](01-architecture.md#what-the-core-draws). It shows:

- An address field (addresses only, no search), the current page and a plain list of every open tab
- Each mod, with an on/off switch and its last error
- "Return to last working version" and "Restore data"

It opens with a fixed shortcut, from the macOS menu bar, or after repeated crashes.

## Requirements

| ID | Requirement | Level |
|---|---|---|
| CM-1 | The first four mods make a usable, if basic, browser | Must |
| CM-2 | Each can be replaced without editing the others | Must |
| CM-3 | Removing a folder never closes the tabs inside it | Must |
| CM-4 | Vertical and horizontal tabs can show different lists at once | Must |
| CM-9 | `tab-organizer` has no notion of direction. The same list works in a vertical and a horizontal view, also at once | Must |
| CM-5 | Turning off `bookmarks` doesn't break any other mod | Must |
| CM-6 | A first launch with no data leads to a focused address field | Must |
| CM-7 | Moving a tab to a list nobody shows never hides it | Must |
| CM-8 | The shipped mods are small and readable enough to serve as examples | Must |
