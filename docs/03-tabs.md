# 3. Tabs

WebKit has no tabs, so this system is ours. The core keeps a **flat, unordered set of tabs**, and mods decide how to arrange them.

Evidence: [research/tabs-data.md](research/tabs-data.md).

## How the pieces relate

```mermaid
erDiagram
    PROFILE ||--o{ TAB : "has"
    TAB |o--o{ TAB : "opened"
    TAB ||--o| PAGE : "may have a live"
    WINDOW ||--o{ PANE : "contains"
    PANE |o--o| TAB : "shows"
    TAB ||--o{ TAB_DATA : "carries"
    MOD ||--o{ TAB_DATA : "owns"
```

A tab can exist without a page, and it belongs to a profile rather than a window. "Each window has its own tabs" is therefore something a mod can choose.

## The tab record

A fact belongs here if a mod could not work it out later.

```ts
interface Tab {
  id: string;                // a GUID: permanent, the same after restart and reopen
  type: "web" | "mod";
  title: string;
  profile: ProfileId;        // cannot change
  private: boolean;

  openedAt: number;
  openedBy: "user" | "page" | "mod" | "external" | "duplicate";
  openerId?: TabId;          // kept even if the opener closes
  lastViewedAt?: number;     // missing: never viewed
  closedAt?: number;         // present: in the closed list

  live: "none" | "loading" | "ready" | "unloaded" | "crashed";
  audible?: boolean;         // missing when the engine can't tell
  muted?: boolean;
  capturing: ("camera" | "microphone" | "screen")[];

  // Only when type is "web"
  url?: string;
  icon?: IconRef;
  canGoBack?: boolean;
  canGoForward?: boolean;

  // Only when type is "mod"
  mod?: ModId;
  view?: string;
  props?: Json;
}
```

So far there are `id`, `title`, `url`, `live` (`none`, `loading` or `ready`), `canGoBack`, `canGoForward`, `openedAt` and `lastViewedAt`. All are saved except `live`, `canGoBack` and `canGoForward`. The earlier pages of a tab aren't kept after a restart yet, so both are `false` then. Times are milliseconds, as in JavaScript's `Date.now()`.

`lastViewedAt` is updated when a tab becomes visible **and** when it stops being visible. Otherwise a tab you watched for three hours would look three hours old.

A tab can hold a web page or a mod's view, so history or settings can open as ordinary tabs. A terminal could become a third type later. **It was built without a `type`**: a tab with a mod has the address `mod://` and the mod's name. See [view mods in a tab](19-mods-in-tabs-plan.md).

## Functions

All of these are plain functions from `core/tabs`. Functions marked **MVP** are built in stage 4.

```ts
// Read: from anywhere. While drawing, the view also follows what it read.
getOpenTabs()              // MVP
getShownTab()              // MVP: nothing if no tab is open
getTab(id);  getClosedTabs()

// Change: from clicks, commands and events. Refused while drawing.
openTab(url, { background?, openerId?, profile? })       // MVP: openTab(url)
showTab(id, pane?)                                       // MVP: showTab(id)
closeTab(id)                                             // MVP
navigateTab(id, url);  reloadTab(id)                     // MVP
goBackInTab(id);  goForwardInTab(id)                     // MVP
// openModInTab() became openTab("mod://bookmarks-page")
closeTabs(ids)             // one undo for the whole batch
reopenTab(id);  duplicateTab(id)
setTabMuted(id, on)        // mods can't unload a tab: see docs/32-unloading-idle-tabs-plan.md
forgetClosedTabs(ids)      // permanently remove from the closed list
```

**A change happens just after the click or event that asked for it finishes**, because it needs the window. Reading tabs later in the same click still shows the old state. An ID for a tab that has gone does nothing. Text that isn't an ID, or an address that isn't complete, is an error.

There is one way to read tabs, so nothing here starts with `use`: the same function works in `render()` and in a click.

There is **no** `move`, `pin`, `group` or `nextTab`. "Next" depends on the list you are looking at, so it is a mod command.

## Panes

**After the MVP**, which shows one tab at a time.

A pane is one part of the window's `pages` area, showing one tab. The core records which panes exist and what they show. **The core's [layout](05-ui.md#the-layout) decides where they go.** How splitting and dragging work is in [Panes and splits](05-ui.md#panes-and-splits).

```ts
interface Pane { id: PaneId; window: WindowId; tabId?: TabId }

getPanes(window);  getPane(id);  getActivePane(window)
createPane({ tabId?, beside?, side? });  closePane(id);  focusPane(id)
```

- Every window starts with one pane. IDs are unique across windows.
- The **active pane** is the last one focused in its window, by a click, a shortcut or `focusPane`.
- The **shown tab** is the one in the active pane.
- `showTab(id)` uses the active pane. If the tab is already visible in that window, that pane is focused instead.
- `showTab(id, pane)` moves the tab there. The pane it left asks `pane.next` what to show.
- `createPane` puts the new pane to the `side` (`left`, `right`, `top` or `bottom`) of the pane named by `beside`. Without them, it goes to the right of the active pane. It opens in the same window as that pane.
- Closing a pane never closes its tab.
- Not drawing a pane hides its page. It isn't closed or reloaded.

## Order and folders

If a sidebar and a top bar each kept their own order, they could disagree or show a tab twice. One data mod, **`tab-organizer`**, keeps the order and folders, and both views read it.

```mermaid
flowchart LR
    core["Core: unordered tabs"] --> org["tab-organizer mod: lists, folders, order, pins"]
    org -->|"list: main"| vt["vertical-tabs"]
    org -->|"list: google"| ht["horizontal-tabs"]
    vt -->|"move this after that"| org
    ht -->|"move this after that"| org
```

The tab organizer keeps four promises:

1. Every open tab is in exactly one list.
2. An unknown tab gets a place; it is never dropped. If nothing on screen shows its list, it appears in the default list.
3. Moves are relative ("after tab X"), so hidden rows don't confuse them.
4. A reopened tab returns to its old place.

### "Put Notion in a folder, and Google results on top"

An ordinary function in the tab organizer decides where a tab goes. The core knows nothing about it.

```js
// mods/tab-organizer/assign.js
export function assign(tab) {
  if (isGoogleSearch(tab)) return { list: "google" };
  if (isSite(tab, "notion.so", "notion.com")) {
    return { list: "main", folder: { key: "notion", name: "Notion" } };
  }
  return { list: "main" };
}
```

The tab organizer creates the folder the first time it is needed. The `key` identifies it, so renaming it on screen doesn't create a second one.

If you drag a tab somewhere yourself, that choice wins over `assign` until the tab closes. Navigation runs `assign` again for tabs you haven't placed by hand.

This isn't the fixed `match`/`put` format we rejected. It is normal code in a replaceable mod, so it can use any logic.

## Attaching data to a tab

```js
const note = getTabData(tab.id, "note", "");   // read, from anywhere
setTabData(tab.id, "note", "read later");      // in a click: change
```

Each mod has a private space on every tab, up to 64 KiB.

| When | What happens to the data |
|---|---|
| Tab navigates, closes, reopens, or the app restarts | Kept |
| Tab is duplicated | Not copied; mods are told and can copy it |
| Tab is permanently forgotten | Deleted |
| Mod is uninstalled | Goes to a 30-day trash |
| Tab is private | Held in memory only |

### Private tabs

Mods need the `tabs.private` permission to see private tabs. Without it, `getOpenTabs()` leaves them out and no events arrive. The shipped tab organizer and tab views have it, because otherwise private tabs would be invisible. The tab organizer keeps their positions in tab data, which stays in memory, never in its database.

## Closing and restoring

```mermaid
stateDiagram-v2
    [*] --> Open
    Open --> Closed: close
    Closed --> Open: reopen, with the same id and data
    Closed --> Forgotten: 30 days, or more than 1,000 closed tabs
    Forgotten --> [*]
```

Closing a tab never destroys it immediately. Private tabs are the exception: they are forgotten at once.

Open tabs and pane contents are saved as they change, so a crash should lose at most the last moment. Back/forward history is restored from WebKit's saved state when possible; if WebKit can't read it, the address is loaded again.

When the visible tab closes, the core asks a mod what to show next (`pane.next`). Without an answer, it shows the most recently viewed tab.

## Requirements

| ID | Requirement | Level |
|---|---|---|
| TAB-1 | Tab IDs are permanent and never reused | Must |
| TAB-2 | Open tabs survive quitting and crashing | Must |
| TAB-3 | Every close can be undone, including closing many at once, except private tabs | Must |
| TAB-4 | Every open tab is reachable, even if a mod hides it | Must |
| TAB-5 | Mods can attach private data to a tab | Must |
| TAB-6 | A title change doesn't redraw mods that don't show tabs | Must |
| TAB-7 | The order is shared by every view that shows it | Must |
| TAB-8 | If a mod closes more than 10 tabs without your click, hold the closing and ask once. You can allow that mod from then on, for example for automatic archiving. | Must |
| TAB-9 | Stays smooth with 500 tabs | Should |
| TAB-10 | Panes can be created, split, focused and closed by a mod | Must |
| TAB-11 | Multiple windows | Should |
| TAB-12 | Drag a tab out to make a new window | Later |

The numbers here are starting points to test.
