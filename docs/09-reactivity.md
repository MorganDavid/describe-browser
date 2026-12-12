# 9. Reactivity

How a change anywhere reaches the screen. One model covers core facts, saved settings and data mods.

## The idea

**The core remembers what each view read while drawing. When any of it changes, the core redraws that view.** Nobody subscribes or sends updates by hand.

```mermaid
flowchart LR
    subgraph sources["Sources: real data"]
        tabs["Tabs (core)"]
        kv["Saved settings"]
        db[("Data mod databases")]
    end
    subgraph queries["Queries: worked out by data mods"]
        items["organizer.items"]
        list["bookmarks.list"]
    end
    subgraph views["Views: what you see"]
        vt["vertical-tabs"]
        bp["bookmarks-panel"]
        win["window"]
    end
    tabs --> items --> vt
    tabs --> vt
    db --> items
    db --> list --> bp
    kv --> win
```

There are only these three steps. Because a data mod can't use another data mod, a query never depends on another mod's query, so a change passes through **at most one query** before reaching a view.

## What a view looks like

```js
import { View, v_flex, div, text } from "gpui-kit";
import { useDatamod, datamod } from "core/data";
import { tabs } from "core/tabs";

export default class BookmarksPanel extends View {
  init(_props, _cx) {
    this.folder = "Work";                       // local state
  }

  render(cx) {
    const { data, status } = useDatamod("bookmarks").list({ folder: this.folder });

    if (status === "missing") return text("No bookmarks mod is turned on");
    if (status === "loading") return text("Loading");

    return v_flex().gap(4).children(data.items.map((b) =>
      div().id(b.id).child(b.title)
        .on_click(() => tabs.open({ content: { type: "web", url: b.url } }))));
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
| Bookmarks, folders, history | Data mod | Automatic |
| Sidebar width, open folders | `kv` | Automatic |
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

Everything readable has a **key** and a **version number**:

| Key | Changes when |
|---|---|
| `tabs` | A tab opens, closes or has any visible change |
| `tab:12` | That tab changes |
| `panes:w1` | A pane in window 1 changes |
| `kv:window/sidebarWidth` | That setting changes |
| `db:bookmarks/bookmarks` | That collection changes |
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

Views and queries are tracked by the same code. That is why `organizer.items` updates when a tab opens, even though nothing in the organizer's database changed.

Notes about what was read are replaced on every draw. If a section closes and stops reading bookmarks, bookmarks no longer redraw that view.

### What is already there

| Part | Source |
|---|---|
| Letting mods call Rust | gpui-shell, `HostModule` |
| Redrawing a view from Rust | gpui-shell, `runtime.refresh` |
| Version numbers and tracking reads | Herdr has this in its own app code (`src/mods.rs`); gpui-shell doesn't |
| Tracking queries from data mods | **New; nobody has built this here** |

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
| `ready` | Current | Normal |
| `stale` | Last known | Being recalculated after a reload, or the mod is restarting |
| `missing` | Empty | No such data mod is turned on, or its `api` doesn't match |
| `error` | Last known, if any | The query failed; `error` says why |

An ordinary update stays `ready` and swaps old data for new, so views don't flicker.

**Avoiding a flash of "Loading":** when a view first appears, the core waits for its first reads for up to 100 ms before showing it. After that it appears with `loading`.

Core facts such as `useTabs()` and `useKv()` are always in memory, so they return the value directly with no status.

## Rules for mods

1. **`use…` means "read and follow".** Use it in `render()` and inside queries. Anywhere else is an error.
2. **`render()` and queries only read.** Asking for a change there is an error, because it could redraw forever.
3. **Make changes in clicks, commands and events.**
4. **Read before building rows.** Call `use…` in `render()`, not inside a long list's row function, which runs during layout.
5. **Treat data as read-only.** Changing a returned object does nothing for other mods.

## When two sources briefly disagree

Core facts update at once; database results arrive a moment later. A list could briefly mention a tab that has just closed.

- `useTab(id)` returns nothing for a tab that is gone, and views skip it.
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

1. Adding a bookmark redraws both views that show bookmarks, and no others.
2. A change that gives the same result redraws nothing.
3. 100 changes in one click cause one redraw.
4. Reloading the data mod keeps the old data on screen, marked `stale`.
5. Turning it off gives `missing`, and both views keep working.
6. A query that also reads tabs updates when a tab opens.
7. 500 rows with titles changing every second stay smooth.

## Requirements

| ID | Requirement | Level |
|---|---|---|
| RX-1 | A view redraws when anything it read changes, with no subscribing | Must |
| RX-2 | A view is not redrawn by things it didn't read | Must |
| RX-3 | Core facts, settings and data mods all follow the same model | Must |
| RX-4 | Each view redraws at most once per frame | Must |
| RX-5 | An unchanged result stops the update | Must |
| RX-6 | Reading never blocks drawing | Must |
| RX-7 | Asking for a change while drawing is refused with a clear error | Must |
| RX-8 | Old data stays on screen while a data mod reloads | Must |
| RX-9 | Queries nobody is watching don't run | Should |
| RX-10 | `browser why <mod>` shows what made a view redraw | Should |
