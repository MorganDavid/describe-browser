# 7. Core mods

You listed the browser view, vertical tabs and "something". That something is three mods: **`window`**, which places everything, **`organizer`**, which decides where each tab belongs, and **`address-bar`**, because without it you can't go anywhere.

"Core mod" means shipped with the browser. These use the same API as any other mod, and you can replace them.

## The first five

```mermaid
flowchart TB
    subgraph screen["What you see"]
        window["window"]
        vt["vertical-tabs"]
        ab["address-bar"]
        bv["browser-view"]
    end
    subgraph behind["Data mod: no view"]
        org["organizer"]
    end
    core["Core: tabs, panes, pages"]

    window -->|"places"| vt
    window -->|"places"| ab
    window -->|"places"| bv
    ab -->|"open, navigate"| core
    vt -->|"items, move"| org
    vt -->|"show, close"| core
    bv -->|"which tab is in this pane?"| core
    org -->|"which tabs exist?"| core
```

| Mod | Type | Does | Commands |
|---|---|---|---|
| **`window`** | View | Arranges the sidebar and panes; remembers sizes and what is collapsed | `window.toggle-sidebar`, `window.split-pane`, `window.close-pane` |
| **`browser-view`** | View | Shows the tab in one pane, with loading, crashed and empty states | None |
| **`organizer`** | Data | Keeps lists, folders, pins and order; decides where new tabs go | All its actions, such as `organizer.move` and `organizer.nextTab` |
| **`vertical-tabs`** | View | Draws one list as rows, with dragging, closing and renaming | None |
| **`address-bar`** | View | Shows and edits the address; decides whether text is an address or a search | `address-bar.focus`, `address-bar.new-tab` |

`browser-view` contains no web engine. It is a small mod around the core's `Page` element.

### First launch

```mermaid
sequenceDiagram
    participant Core
    participant Org as organizer
    participant Win as window
    participant AB as address-bar

    Core->>Core: Create core.db, a profile, a window and one empty pane
    Core->>Org: Start data mods
    Org->>Org: Create the default list, "side"
    Core->>Win: Draw the window mod
    Win->>AB: Place the address bar, sidebar and pane
    Core->>AB: No tabs yet, so focus the address field
    Note over AB: You type an address or a search
    AB->>Core: tabs.open(...) in the active pane
```

Defaults shipped with the app: one sidebar, no top bar, a search engine setting, and the usual shortcuts (new tab, close tab, reopen, address field, next and previous tab). If any mod fails during first launch, the recovery screen appears.

### What happens when you click a tab

```mermaid
sequenceDiagram
    actor You
    participant VT as vertical-tabs
    participant Core
    participant BV as browser-view
    participant WebKit

    You->>VT: Click a row
    VT->>Core: tabs.show(id)
    Core->>Core: Put the tab in the active pane, update lastViewedAt
    Core->>WebKit: Wake or create the page if needed
    Core-->>BV: The pane's tab changed
    BV->>Core: Draw Page for the new tab
    Core-->>VT: lastViewedAt changed, so the star disappears
```

The two mods never talk to each other. Both respond to the core, so either can be replaced alone.

## What the organizer offers

```ts
// mods/organizer/types.d.ts
type Item =
  | { type: "tab"; id: TabId; folder: string | null; pinned: boolean; name?: string }
  | { type: "folder"; id: string; key?: string; name: string; parent: string | null };

interface Organizer {
  queries: {
    items(q: { list: string }): Item[];          // tabs and folders, in order
    lists(): { id: string; count: number }[];
  };
  actions: {
    move(a: { id: string; list?: string; folder?: string | null; after?: string | null }): void;
    createFolder(a: { list: string; name: string }): string;
    renameFolder(a: { id: string; name: string }): void;
    removeFolder(a: { id: string }): void;       // tabs inside move out, never close
    setPinned(a: { tabId: string; on: boolean }): void;
    setName(a: { tabId: string; name: string | null }): void;
    nextTab(): void;
    previousTab(): void;
    attach(a: { list: string; viewId: string }): void;   // "I am showing this list"
    detach(a: { viewId: string }): void;
  };
}
```

Views use it like any data mod:

```js
const { data } = useDatamod("organizer").items({ list: "side" });   // while drawing
datamod("organizer").setPinned({ tabId, on: true });                // in a click
```

`items` returns one flat list in display order. Each item names its folder, so a view can indent or hide it.

`attach` keeps tabs from disappearing. If `assign` sends a tab to `top` but no view shows `top`, the organizer returns it in the default list until one does. A collapsed sidebar still counts as showing its list.

## The next mods

```mermaid
flowchart LR
    subgraph data["Data mods"]
        org["organizer"]
        bm["bookmarks"]
        hist["history"]
    end
    subgraph views["View mods"]
        bp["bookmarks-panel"]
        vt["vertical-tabs"]
        ht["horizontal-tabs"]
        ab["address-bar"]
        pal["command-palette"]
        dl["downloads"]
    end
    org --> vt
    org --> ht
    bm --> bp
    org -.->|"suggest"| ab
    bm -.->|"suggest"| ab
    hist -.->|"suggest"| ab
    org -.->|"suggest"| pal
    bm -.->|"suggest"| pal
    hist -.->|"suggest"| pal
```

Arrows show data flowing from data mods to views. Solid means the view is of little use without it; dotted means it simply adds results. Nothing crashes if any of them is off. `downloads` reads the core directly, so it has no arrow.

No data mod points to another. That is [the rule](04-storage-and-data-mods.md#the-three-rules) that keeps this simple.

| Order | Mod | Why at this point |
|---|---|---|
| 6 | `horizontal-tabs` | Proves two views can share one order, and dragging between mods |
| 7 | `bookmarks` and `bookmarks-panel` | Proves a data mod with a separate view |
| 8 | `command-palette` | Proves overlays and commands |
| 9 | `toasts` | Draws the notices other mods send |
| 10 | `history` | Proves events and large storage |
| 11 | `downloads`, `find-in-page`, `settings` | Everyday needs |

The address bar and palette call `useDatamods("suggest", { text })`, which asks every data mod that has a `suggest` query. A new data mod appears there without changing either view.

## How your example requests map to mods

| Request | File the agent edits |
|---|---|
| "More spacing between tabs" | `vertical-tabs/main.js` |
| "Star tabs I haven't read today" | `vertical-tabs/main.js` |
| "Notion links go in a subfolder" | `organizer/assign.js` |
| "Vertical and horizontal tabs, only Google results on top" | `organizer/assign.js` and `window/main.js` |
| "Show bookmarks under my tabs" | `window/main.js`, to place `bookmarks-panel` |
| "Archive tabs after 12 hours" | `organizer/main.js`, which knows what is pinned |
| "Show time spent on each site" | A new data mod, and a view to draw it |

Requests about **where a tab belongs** go to the organizer. Requests to **remember something new** need a data mod. Requests about **how things look** go to a view. Requests about **what is on screen** go to the window. The agent guide should begin with that rule.

## Recovery screen

The recovery screen is part of the core and contains no JavaScript. The few other things the core draws are listed in [Architecture](01-architecture.md#what-the-core-draws). It shows:

- An address field (addresses only, no search), the current page and a plain list of every open tab
- Each mod, with an on/off switch and its last error
- "Return to last working version" and "Restore data"

It opens with a fixed shortcut, from the macOS menu bar, or after repeated crashes.

## Requirements

| ID | Requirement | Level |
|---|---|---|
| CM-1 | The first five mods make a usable, if basic, browser | Must |
| CM-2 | Each can be replaced without editing the others | Must |
| CM-3 | Removing a folder never closes the tabs inside it | Must |
| CM-4 | Vertical and horizontal tabs can show different lists at once | Must |
| CM-5 | Turning off `bookmarks` doesn't break any other mod | Must |
| CM-6 | A first launch with no data leads to a focused address field | Must |
| CM-7 | Moving a tab to a list nobody shows never hides it | Must |
| CM-8 | The shipped mods are small and readable enough to serve as examples | Must |
