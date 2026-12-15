# 9. Reactivity

> **Stage 1 is built, also for data mods** (13 December 2026). The functions are called `readFromDataMod` and `runAction`, not `useDatamod` and `datamod`. See the [build plan](11-data-mods-plan.md#what-mods-look-like).
>
> **Views are now selective too** (15 December 2026). A change runs only the mods that read it, by the exact key, and only their panels are drawn again. That replaces stage 2. See [Redraw only what changed](23-redraw-only-what-changed-plan.md). Queries of data mods still all run again when a tab changes, as in stage 1.

How a change anywhere reaches the screen. One model covers core facts, saved settings and data mods.

## The idea

**The core remembers what each view read while drawing. When any of it changes, the core redraws that view.** Nobody subscribes or sends updates by hand.

We can always tell what changed, because **there is only one way to change anything**: a core function. Mods can't open SQLite directly, so every `put`, `delete`, `kv.set` and `openTab` passes through code that can say "this changed".

That also means we can start simple.

## Build it in three stages

The mod's code is **the same in every stage**. Only the core gets more selective.

| Stage | When something changes | Identified by | Use for |
|---|---|---|---|
| **1. Everything** | Rerun the queries in use and redraw every visible view, once per frame | Nothing; one shared version number | Prototype B |
| **2. By source** | Redraw only views that read that source | A name: `tabs`, `panes`, `layout`, `kv:vertical-tabs`, `data:bookmarks` | First real version |
| **3. By item** | Redraw only views that read that item or result | `tab:<id>`, `db:bookmarks/bookmarks`, one query's result | Only where measurements show a need |

```mermaid
flowchart LR
    w["Any change: openTab, kv.set, db.put"] --> p["publish(key)"]
    p --> s{"Which stage?"}
    s -->|"1"| all["Every visible view"]
    s -->|"2"| some["Views that read this source"]
    s -->|"3"| few["Views that read this item"]
```

**The gap we leave for later** is two functions in the core, `read(key)` and `publish(key)`. From day one, every read and every change passes its detailed key, such as `tab:<id>`. Stage 1 ignores the key, stage 2 uses only the first part, and stage 3 uses all of it. Moving up a stage changes those two functions and no mods.

**What was built instead of stage 2.** Views already passed exact keys to `read(key)`, so the rougher names weren't needed. The core keeps one set of keys for each running mod, not for each view in it, and there are no version numbers: a key is only published after a real change.

**Stage 2 may be enough for good.** "Redraw all the tabs when any tab changes" is perfectly acceptable if it takes a millisecond or two. Herdr works at about this level.

**Stage 1 had one known weakness.** Loading pages report progress many times a second, which redrew everything each time. Swiping back on a website stuttered because of it.

The rest of this document describes the full design, stage 3. Stages 1 and 2 are the same with less precise keys.

```mermaid
flowchart LR
    subgraph sources["Sources: real data"]
        tabs["Tabs (core)"]
        kv["Saved settings"]
        db[("Data mod databases")]
    end
    subgraph queries["Queries: worked out by data mods"]
        items["tab-organizer.items"]
        list["bookmarks.list"]
    end
    subgraph views["Views: what you see"]
        vt["vertical-tabs"]
        bp["bookmarks-panel"]
    end
    tabs --> items --> vt
    tabs --> vt
    db --> items
    db --> list --> bp
    kv --> vt
```

There are only these three steps. Because a data mod can't use another data mod, a query never depends on another mod's query, so a change passes through **at most one query** before reaching a view.

## What a view looks like

```js
import { View, div } from "gpui-kit";
import { v_flex } from "gpui-base";
import { useDatamod, datamod } from "core/data";
import { openTab } from "core/tabs";

export default class BookmarksPanel extends View {
  init(_props, _cx) {
    this.folder = "Work";                       // local state
  }

  render(cx) {
    const { data, status } = useDatamod("bookmarks").list({ folder: this.folder });

    if (status === "missing") return div().child("No bookmarks mod is turned on");
    if (status === "loading") return div().child("Loading");

    return v_flex().gap(4).children(data.items.map((b) =>
      div().id(b.id).child(b.title)
        .on_click(() => openTab(b.url))));
  }

  showFolder(name, cx) {
    this.folder = name;
    cx.notify();                                // local change: ask for a redraw
  }
}
```

| State | Where it lives | What redraws the view |
|---|---|---|
| Tabs, panes, pages | Core | Automatic |
| Where each mod sits, its size, whether it is hidden | Core, in the [layout](05-ui.md#the-layout) | Automatic |
| Bookmarks, folders, history | Data mod | Automatic |
| Open folders | `kv` | Automatic |
| Menu open, text being typed | `this` | You call `cx.notify()` |

## How a change reaches the view

```mermaid
sequenceDiagram
    actor You
    participant Menu as Page menu (view)
    participant Core
    participant BM as bookmarks (data mod)
    participant DB as bookmarks database
    participant Panel as bookmarks-panel (view)

    Note over Core,Panel: Earlier: the panel drew, so the core noted "panel read bookmarks.list, version 5"
    You->>Menu: Click "Bookmark this page"
    Menu->>Core: datamod("bookmarks").add(...)
    Core->>BM: Run add, as the bookmarks mod
    BM->>DB: Save
    DB-->>Core: The "bookmarks" collection changed
    Core->>Core: bookmarks.list depends on it, so it is out of date
    Core->>BM: Run list again
    BM-->>Core: New result
    alt Result is different
        Core->>Core: bookmarks.list is now version 6
        Core->>Panel: Redraw
        Panel->>Core: useDatamod("bookmarks").list(...)
        Core-->>Panel: The saved version 6 result
    else Result is the same
        Core->>Core: Stop here
    end
```

The data mod and the view never talk directly. The data mod doesn't know who is watching, and the view doesn't know why it was redrawn.

## How the core does it

Everything readable has a **key** and a **version number**. The key is made of who owns the data and what it is:

| Key | Changes when |
|---|---|
| `tabs` | A tab opens, closes or has any visible change |
| `tab:<id>` | That tab changes |
| `panes:w1` | A pane in window 1 changes |
| `layout` | A panel moves, or is resized, shown or hidden |
| `kv:vertical-tabs/openFolders` | That setting changes |
| `db:bookmarks/bookmarks` | That collection changes: first the mod, then the collection |
| `query:bookmarks.list({"folder":"Work"})` | That query's result changes |

```rust
// Simplified. A view or query reads something:
fn read(reader: ReaderId, key: Key) -> Value {
    reads[reader].insert(key, versions[key]);
    values[key].clone()
}

// Something changed:
fn publish(key: Key, value: Value) {
    if values[key] == value { return; }        // same result: stop
    values[key] = value;
    versions[key] += 1;
    mark_out_of_date(readers_of(key));         // views and queries
}
```

Views and queries are tracked by the same code. That is why `tab-organizer.items` updates when a tab opens, even though nothing in its database changed.

Notes about what was read are replaced on every draw. If a section closes and stops reading bookmarks, bookmarks no longer redraw that view.

### What is already there

| Part | Source |
|---|---|
| Letting mods call Rust | gpui-shell, `HostModule` |
| Redrawing a view from Rust | gpui-shell, `runtime.refresh` |
| Version numbers and tracking reads | Herdr has this in its own app code (`src/mods.rs`); gpui-shell doesn't |
| Tracking queries from data mods | **New; nobody has built this here** |

Redrawing the window isn't enough: gpui-shell reuses a mod's last description unless `refresh` is called on its view.

The tracking shouldn't need changes to gpui-shell. Running data mods with no view probably does.

## The order within one update

```mermaid
flowchart TB
    a["1. Run clicks, commands and events"] --> b["2. Save their changes"]
    b --> c["3. Mark queries and views out of date"]
    c --> d["4. Rerun queries that a visible view uses"]
    d --> e["5. Drop results that didn't change"]
    e --> f["6. Redraw each affected view once"]
    d -.->|"needs the database"| g["Finish in the background"]
    g -.-> e
```

- Many changes at once, such as closing 50 tabs, cause **one** redraw.
- Queries nobody is looking at aren't rerun. They are marked out of date and rerun when next read.
- Steps 4 and 6 happen between draws, because gpui-shell doesn't allow one mod's JavaScript to be run from inside another's `render`.

## Status

Reading a data mod never waits. It returns what is known now:

| Status | `data` | Meaning |
|---|---|---|
| `loading` | Empty | First read; a result is coming |
| `ready` | The latest result | Normal, also while a query runs again or the mod reloads |
| `missing` | Empty | No such data mod is turned on, or its `api` doesn't match |
| `error` | Last known, if any | The query failed; `error` says why |

An ordinary update stays `ready` and swaps old data for new, so views don't flicker.

**Avoiding a flash of "Loading":** when a view first appears, the core waits for its first reads for up to 100 ms before showing it. After that it appears with `loading`.

Core facts such as `getOpenTabs()` and `useKv()` are always in memory, so they return the value directly with no status.

## Rules for mods

1. **Reading tabs works anywhere.** In `render()` and queries, `getOpenTabs()` and the other `get…` functions also follow what they read. In a click, they just return it. The `use…` functions, for settings and data mods, work only in `render()` and queries.
2. **`render()` and queries only read.** Asking for a change there is an error, because it could redraw forever.
3. **Make changes in clicks, commands and events.** They take effect just after the click or event finishes.
4. **Read before building rows.** Call `get…` and `use…` in `render()`, not inside a long list's row function, which runs during layout.
5. **Treat data as read-only.** Changing a returned object does nothing for other mods.

## When two sources briefly disagree

Core facts update at once; database results arrive a moment later. A list could briefly mention a tab that has just closed.

- `getTab(id)` returns nothing for a tab that is gone, and views skip it.
- After a drag, the core holds the dropped position until the new order arrives. See [Interface](05-ui.md#dragging).
- `await datamod("bookmarks").add(...)` finishes once the change is saved. Views update just after.

## Cost

A change redraws **the whole view mod**, not one row. gpui-shell's own documentation puts describing 443 elements at about 1.4 ms, against 8.3 ms for a frame at 120 Hz. We haven't measured it ourselves.

| If it is too slow | Do this |
|---|---|
| Long lists | Use gpui-shell's virtual list, which describes only the rows on screen |
| Titles and loading progress changing constantly | Already grouped to once per frame |
| One busy part of a large mod | Split it into its own nested view |
| Large query results | Page or search; never return all of history |

Hover, animation and dragging don't run `render()` at all.

## What must be proven

Prototype B tests this with a small data mod and two views:

**Stage 1, must pass:**

1. Adding a bookmark updates both views that show bookmarks.
2. 100 changes in one click cause one redraw.
3. Reloading the data mod keeps the old data on screen until the new version has answered. Then the views draw again.
4. Turning it off gives `missing`, and both views keep working.
5. A query that also reads tabs updates when a tab opens.
6. 500 rows with titles changing every second: measure the time per redraw.

All pass. Number 4 was tested with a data mod that isn't installed, because nothing can be turned off yet. For 6, see the [measurements](11-data-mods-plan.md#built).

**Then switch on stage 2, without editing the mods:**

7. A view that doesn't read bookmarks isn't redrawn.
8. Measure test 6 again. If it fits comfortably within a frame, don't build stage 3.

Number 7 passes, and no mod was edited for it. Number 8 wasn't measured again. Swipes were: see [the numbers](23-redraw-only-what-changed-plan.md#what-was-measured).

## Requirements

| ID | Requirement | Level |
|---|---|---|
| RX-1 | A view redraws when anything it read changes, with no subscribing | Must |
| RX-2 | A view is not redrawn by sources it didn't read (stage 2). Built, for each mod and not for each view in it | Must for the first real version |
| RX-3 | Core facts, settings and data mods all follow the same model | Must |
| RX-4 | Each view redraws at most once per frame | Must |
| RX-5 | An unchanged result stops the update (stage 3) | Later, if measured as needed |
| RX-6 | Reading never blocks drawing | Must |
| RX-7 | Asking for a change while drawing is refused with a clear error | Must |
| RX-8 | Old data stays on screen while a data mod reloads | Must |
| RX-9 | Queries nobody is watching don't run | Should |
| RX-10 | `browser why <mod>` shows what made a view redraw | Should |
| RX-11 | Moving from one stage to the next needs no change to any mod | Must |
| RX-12 | Every read and change passes a detailed key from the start | Must |
