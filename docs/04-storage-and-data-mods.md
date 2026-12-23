# 4. Storage and data mods

This document covers where data lives and how a mod offers it to others. How changes reach the screen is in [Reactivity](09-reactivity.md).

Evidence: [research/tabs-data.md](research/tabs-data.md).

> **The names here are not final.** Rust can give mods only plain functions and elements, not objects such as `kv`, `db` or `datamod("bookmarks")`. Reading and changing a data mod is built, with plain functions: [`readFromDataMod` and `runDataModAction`](11-data-mods-plan.md#what-mods-look-like). The examples here still show the old names. Storage is built too: see [where it is, and what can go wrong](11-data-mods-plan.md#where-it-is-and-what-can-go-wrong).
>
> **Changed on 13 December 2026:** there are no collections, versions or migrations for mods, and no `openDb`. Data mods use a [simple key/value store](11-data-mods-plan.md#step-4-save-data-mods-data-m).

## Two kinds of mod

| | **Data mod** | **View mod** |
|---|---|---|
| Examples | `tab-organizer`, `bookmarks`, `history` | `vertical-tabs`, `address-bar`, `bookmarks-panel` |
| Draws something | Never | Always |
| Runs | Once, all the time | Once for each panel it is shown |
| Database | Yes | No, only small saved settings |
| Offers data and actions | Yes | No |
| Can read | The core and its own data | The core, its own settings and **any data mod** |
| Can ask for changes from | The core | The core and **any data mod** |

```mermaid
flowchart LR
    core["Core: tabs, pages, storage"]
    subgraph data["Data mods"]
        org["tab-organizer"]
        bm["bookmarks"]
        hist["history"]
    end
    subgraph views["View mods"]
        vt["vertical-tabs"]
        bp["bookmarks-panel"]
        pal["command-palette"]
    end
    core --> data
    core --> views
    org --> vt
    bm --> bp
    bm --> pal
    hist --> pal
```

Arrows show the direction data flows. It only ever goes left to right.

### The three rules

1. **Each data mod owns its data.** Nobody else can write to it.
2. **Others ask for changes through its actions**, such as `datamod("bookmarks").add(...)`.
3. **A data mod never uses another data mod.** It reads only the core and itself.

Rule 3 means data mods can't depend on each other in a loop, so there is no loading order to work out and nothing to detect. If two sources need combining, the view does it:

| Need | How |
|---|---|
| Show bookmarks with their last visit | The view reads `bookmarks` and `history` and joins them |
| Two views need the same join | Each keeps its own copy of the helper, so each can be shared by itself |
| Archive old tabs, but not pinned ones | Add it to `tab-organizer`, which already knows what is pinned |
| A mod that truly needs both | Make one data mod that owns both |

The cost is that a joined result can't itself be offered as a data mod. We can relax the rule later without breaking mods; adding it later would break them. So we start strict.

## Using a data mod

There is **one way** to use every data mod. No mod needs its own special hook.

```js
import { useDatamod, datamod } from "core/data";

// While drawing: read, and redraw when it changes
const { data, status } = useDatamod("bookmarks").list({ folder: "Work" });

// In a click or command: ask for a change
await datamod("bookmarks").add({ url, title });

// In a click or command: read once, without following changes
const existing = await datamod("bookmarks").forUrl(url);
```

| | `useDatamod(name)` | `datamod(name)` |
|---|---|---|
| Use it in | `render()` | Clicks, commands, events |
| Offers | Queries only | Queries and actions |
| Returns | `{ data, status }` immediately | A promise |
| Follows changes | Yes | No |

`useDatamod` is not a React hook. It can be called inside conditions and loops.

A misspelled query or action gives an error listing the valid names.

### Asking every data mod at once

Some views want results from whoever has them, such as address bar suggestions:

```js
const groups = useDatamods("suggest", { text });
// [{ mod: "history", data, status }, { mod: "bookmarks", data, status }]
```

Any data mod with a `suggest` query is included, so a new mod joins in without the address bar changing. You control the order in settings.

## Writing a data mod

This is `mods/bookmarks/mod.json`. The folder name is the mod's ID.

```json
{
  "type": "data",
  "version": "1.0.0",
  "core": "1",
  "api": 1,
  "entry": "main.js",
  "queries": ["list", "forUrl", "suggest"],
  "actions": {
    "add":    { "title": "Add bookmark", "args": { "url": "string", "title": "string", "folder": "string?" } },
    "remove": { "title": "Remove bookmark", "args": { "id": "string" } }
  },
  "permissions": []
}
```

```js
// mods/bookmarks/main.js
import { dataMod, openDb } from "core/data";
import { newId } from "core/system";

const db = openDb({
  version: 1,
  collections: {
    bookmarks: { key: "id", indexes: ["url", "folder"], search: ["title", "url"] },
  },
});

export default dataMod({
  queries: {
    // No folder given: everything. folder: null means "not in a folder".
    list: ({ folder, after } = {}) =>
      folder === undefined
        ? db.bookmarks.query({ after, limit: 200 })
        : db.bookmarks.query({ index: "folder", equals: folder, after, limit: 200 }),

    forUrl: async (url) => {
      const found = await db.bookmarks.query({ index: "url", equals: url, limit: 1 });
      return found.items[0] ?? null;
    },

    suggest: ({ text }) => db.bookmarks.search(text, { limit: 5 }),
  },

  actions: {
    async add({ url, title, folder = null }) {
      const bookmark = { id: newId(), url, title, folder };
      await db.bookmarks.put(bookmark);
      return bookmark;
    },
    remove: ({ id }) => db.bookmarks.delete(id),
  },

  // Optional: react to things the core reports
  events: {
    "data.clear_requested": async (request) => { /* ... */ },
  },
});
```

That is the whole mod. The core handles caching, following changes and redrawing.

**Actions are also commands.** `bookmarks.add` can be used by a shortcut, the command palette, the `browser` command-line tool or another mod's click handler, with nothing more to write.

### Types

A data mod can include `types.d.ts` describing its queries and actions. The core combines these so editors and agents see the right types for `useDatamod("bookmarks")`. Mods stay plain JavaScript.

### How it runs

Queries and actions always run **as the data mod**, whoever asked. This matters because in gpui-shell code normally runs with the caller's identity, so a directly shared function would open the *caller's* storage.

Only plain data crosses between mods: text, numbers, lists and objects, never functions.

## Replacing a data mod

Views name `"bookmarks"`, not a folder. Another mod, here `mods/my-bookmarks/`, can offer the same name in its `mod.json`:

```json
{ "type": "data", "provides": "bookmarks", "api": 1 }
```

| Case | What happens |
|---|---|
| Two mods offer `bookmarks` | You choose in settings; installing one never switches silently |
| The replacement lacks a query or action | `check` lists what is missing before you switch |
| Moving your data | The new mod imports the old mod's exported data; the old data is kept |
| `bookmarks` is off or missing | Views get `status: "missing"` and keep working |
| A breaking change | `api` goes up by one. Views state what they need: `"uses": { "bookmarks": 1 }` |

## Storage

Use **SQLite**, with one database for the core and one for each data mod.

```mermaid
flowchart LR
    bm["bookmarks"] --> api["Storage API: limits, change tracking"]
    hist["history"] --> api
    vt["vertical-tabs"] -->|"small settings only"| api
    api --> d1[("bookmarks data.db")]
    api --> d2[("history data.db")]
    api --> d3[("core.db")]
    tabs["Tab store"] --> d3
    api -->|"secrets only"| keychain["macOS Keychain"]
```

| Option | Why not |
|---|---|
| One shared key-value store | No owner; one bad mod can damage everyone's data |
| A JSON file per mod | Rewrites the whole file each time; too slow for history |
| One SQLite file for everything | One mod can fill, lock or damage it |
| Raw SQL for mods | Harder to limit, track and migrate safely |

### Key-value, for any mod

```js
import { kv, useKv } from "core/storage";

const width = useKv("width", 240);   // in render: read and follow
kv.set("width", 300);                // in a click: change
```

A view mod's settings are private to it. If another mod needs to see them, they belong in a data mod.

### Saved items, for data mods

```js
const saved = await saveItem({ url, title, folder: "Work" });
const everything = await getAllItems();
await deleteItem(saved.id);
```

Only `id` is indexed. Mods have no schema and write no SQL. See the [build plan](11-data-mods-plan.md#step-4-save-data-mods-data-m).

### IDs

Every ID is a GUID of version 7: text in JavaScript, 16 bytes in SQLite. Mods get them from `newId()`. The rules, and why version 7, are in the [build plan](11-data-mods-plan.md#every-id-is-a-guid).

### Rules

| Topic | Rule (starting values) |
|---|---|
| Limits | Key-value 1 MiB per mod. A database stops at 500 MiB. |
| Large results | At most 10,000 items at a time |
| Changing the format | Mods add fields and expect old items to lack them. Nothing is migrated. |
| Backups | Daily when changed; keep 7. Before every mod update isn't built, because there are no updates yet |
| Damage | Set the file aside, restore the last good backup and tell you |
| Uninstalling | Data stays where it is for now. Later, a 30-day trash |
| Secrets | Keychain only; never in logs, exports or backups |

## Commands, events and decisions

| | Question | Who handles it | If it is slow or fails |
|---|---|---|---|
| **Command** | "Do this" | One owner | The caller gets an error |
| **Event** | "This happened" | Everyone interested | Others carry on |
| **Decision** | "What should happen?" | In order; the first answer wins | Skipped; the core default is used |

**Commands** are named `<mod>.<name>`. The browser has a few of its own, such as `browser.goBack`, so no mod can be called `browser`. A data mod's actions are commands automatically. A view mod can add commands about what is on screen, such as `address-bar.focus`; these go to the focused copy, or the most recently used one.

**Events** come only from the core: navigation, title and icon changes, tab opened, shown, hidden, closed, reopened and forgotten, downloads, blocked popups, window focus, the person going idle or returning, the Mac sleeping and waking, and "clear browsing data". These are enough for history to be a mod. The core briefly stores navigation events so a reloading history mod doesn't miss visits.

Mods don't send events to each other. A view that cares about bookmarks reads them, and is redrawn when they change.

**Decisions** are a short fixed list, answered by data mods:

| Decision | Question |
|---|---|
| `tab.place` | Where should this new tab appear, and should it be shown? |
| `pane.next` | The visible tab closed; what comes next? |
| `link.open` | Same tab, new tab, or elsewhere? |
| `window.close` | What happens to the window's tabs? |
| `download.place` | Where is it saved? |

Each mod gets 50 ms and each decision 150 ms in total. gpui-shell can't enforce limits this short yet, so we need to add that.

**Never decided by mods:** site permissions, certificate errors, the true page address and recovery.

### The loop that can still happen

Data loops are impossible, but a mod could open a tab every time a tab opens. The core records what caused each event and stops a chain after 16 steps.

## Requirements

| ID | Requirement | Level |
|---|---|---|
| DAT-1 | A mod can't read or write another mod's database through the API | Must |
| DAT-2 | Every data mod is used through the same `useDatamod` and `datamod` calls | Must |
| DAT-3 | Queries and actions always run as the data mod that owns them | Must |
| DAT-4 | Data mods run with no view open | Must |
| DAT-5 | A missing or broken data mod never crashes a view | Must |
| DAT-6 | Data mods need no schema, SQL or migrations | Must |
| DAT-7 | Storage work never blocks drawing | Must |
| DAT-8 | One mod's data can be restored without touching others | Must |
| DAT-9 | Private tabs send no events to mods unless allowed | Must |
| DAT-10 | The core refuses to let a data mod use another data mod | Must |
| DAT-11 | Runaway chains of events are stopped | Must |
| DAT-12 | Data mods can't draw | Must |
| DAT-13 | "Why did this tab open here?" has a recorded answer | Should |
| DAT-14 | Two bookmarks mods can be swapped with data intact | Should |
| DAT-15 | "Clear browsing data" shows which mods confirmed | Should |
| DAT-16 | Sync between devices | Later |
