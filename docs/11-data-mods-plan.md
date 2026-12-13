# 11. Data mods: build plan

**Status: proposed.** Written on 12 December 2026. Nothing here is built, but the riskiest part was [tested](#what-we-tested).

[Storage and data mods](04-storage-and-data-mods.md) and [Reactivity](09-reactivity.md) say what data mods should do. This document says how to build them, and in which order. Where they disagree, this one is newer.

## The idea

A data mod owns data, such as bookmarks, and never draws. Views read it and ask it for changes. All requests go through Rust, so neither side knows the other.

```mermaid
sequenceDiagram
    participant Panel as bookmarks-panel (view)
    participant Core as Data mods (Rust)
    participant BM as bookmarks (data mod)

    BM->>Core: Give me the next request (waits)
    Panel->>Core: While drawing: read bookmarks.list
    Core-->>Panel: status "loading"
    Core-->>BM: Run list
    BM->>Core: The result
    Core->>Panel: Draw again
    Panel->>Core: read bookmarks.list
    Core-->>Panel: status "ready", with the kept result
```

**The data mod asks for work; Rust never calls it.** gpui-shell has no public way for Rust to call a JavaScript function, but a mod can wait for a Rust function to answer. So no patch is needed.

## What we tested

A throwaway test on 12 December 2026, with unpatched gpui-shell 0.13.0, in a GPUI test window:

| Question | Result |
|---|---|
| Can a mod run with no view on screen? | **Yes.** It is started as a view that is never placed, so it never draws |
| Does its code run as itself when a view asks? | **Yes.** `add` ran as `bookmarks`, and the click as `panel` |
| Do errors have a file and line? | **Yes** |
| 100 changes in one click | All answered, in order |
| A query that returns 1,000 small rows | 1 to 2 ms there and back, release build |
| An endless loop in a query | Stopped after 5 seconds, and **the window is frozen until then**. Later requests still work, if each runs separately. The stopped one is never answered, so Rust must give up on it |
| More than 10,000 items in one list | Refused by gpui-shell, with a clear error |

**Not tested:** reloading, a real window, and memory use. Our copy of gpui-shell shows no memory limit.

### A small wrapper

Something must wait for requests and pass them to the mod's functions. Rust can't offer JavaScript to a mod, and gpui-shell refuses files or links that lead outside a mod's folder. So the browser copies the mod to a folder of its own, beside a small `start.js`, and runs that. Errors must be changed to name your file, not the copy.

## When a data mod runs

**Decided:** every installed data mod starts when the browser starts, and runs until you quit or remove it. There is one copy of each, however many views use it. It mostly waits for requests, and closing a view doesn't stop it.

Starting only when a view needs it would save a little memory, but a mod such as history would miss everything before that. Turning one off comes with settings.

## Heavy work goes in data mods

**Decided.** A view mod only describes what to show. Anything that could be slow goes in a data mod.

| In a view mod | In a data mod |
|---|---|
| Read results and describe rows | Search, sort, group or count many items |
| Remember what is open or being typed | Read a large text, such as JSON |
| Ask for a change in a click | Save data, and anything that uses the database |

This helps from step 1, because a query's result is kept. The work is done when [something it uses may have changed](#how-results-are-kept), not at every redraw. It does **not** stop a freeze until data mods [leave the UI thread](#later-off-the-ui-thread). Until then, a data mod should do long work in parts, with an `await` that really waits between them.

## What mods look like

These are plain functions, as in `core/tabs`. They replace `useDatamod(...)` and `datamod(...)`, which need objects that Rust can't give to mods.

```js
// mods/bookmarks/main.js: a data mod
import { newId } from "core/data";

const bookmarks = [];           // until step 4

export default {
  queries: {
    list: ({ folder } = {}) => bookmarks.filter((b) => !folder || b.folder === folder),
  },
  actions: {
    add({ url, title, folder = null }) {
      const bookmark = { id: newId(), url, title, folder };
      bookmarks.push(bookmark);
      return bookmark;
    },
  },
};
```

```js
// In a view mod
import { readFromDataMod, runDataModAction } from "core/data";

// While drawing. Never waits, and draws again when the result changes.
const { status, data } = readFromDataMod("bookmarks", "list", { folder: "Work" });

// In a click. A promise, which fails if the action does.
await runDataModAction("bookmarks", "add", { url, title });
```

| Rule | Enforced by |
|---|---|
| A data mod can't read another data mod | It gets a different `core/data`, without these two functions |
| A query can't change tabs | The same refusal as in `render()` |
| `readFromDataMod` works only while drawing | An error with file and line |
| A misspelled query or action | An error that lists the valid names |

### When an action fails

`runDataModAction` returns a promise, and a failed action makes it fail. The view can catch that and show its own message:

```js
try {
  await runDataModAction("bookmarks", "add", { url, title });
} catch (error) {
  this.message = `Could not save: ${error.message}`;
  cx.notify();
}
```

| What went wrong | What the view gets |
|---|---|
| The action threw an error | That error, with the data mod's file and line |
| No such data mod or action | An error that lists the valid names |
| The data mod is broken and has no working version | An error that says so |
| No answer within 10 seconds | An error. The action may still finish later, so this doesn't prove that nothing changed |

- **Every failed action goes in the problem list**, whether or not the view catches it. It shows above the view that asked, and in `config-problems`. Rust must add it, because gpui-shell says nothing about a failed promise that nobody catches (tested on 13 December 2026).
- **Throw only when something is broken.** For an expected outcome, such as "already bookmarked", return a value that says so. Then it isn't listed as a problem.
- **Nothing is tried again by itself**, because an action that ran twice could add two bookmarks.
- **Changes made before the error stay.** From step 4, an action can save several items in one call. Then either all of them are saved or none.
- **The data mod keeps running**, and other views don't notice.

## Every ID is a GUID

Everything that is created gets a GUID: tabs, bookmarks, folders, panes, windows, requests. No counters, also not inside Rust.

**We use version 7**, whose GUIDs start with the time they were made. With SQLite this matters, because an index stays in order and new rows go at the end. We measured 300,000 rows, saved 100 at a time, with Python's SQLite:

| GUID | Saved as | Time to insert | File |
|---|---|---|---|
| Version 4, random | Text | 4.0 s | 40 MB |
| Version 4, random | 16 bytes | 3.1 s | 27 MB |
| Version 7 | Text | 0.4 s | 41 MB |
| **Version 7** | **16 bytes** | **0.4 s** | **27 MB** |

Finding a row by ID took the same time in all four.

| Topic | Rule |
|---|---|
| In JavaScript | Lowercase text, such as `0198c5f2-…` |
| In SQLite | 16 bytes (`BLOB`), converted only by the storage box. An ID inside a mod's JSON stays text |
| Tables | Also have a `row` number, which SQLite uses itself. It never leaves the storage box |
| Who makes them | The browser. Saving an item without an `id` gives it one. Until step 4, mods call `newId()` |
| What isn't a GUID | Refused as an `id`, with an error. Other versions are accepted, so data can be imported |
| Order | **Never sort by ID.** Clocks change, and imported IDs are older or random. Save a time, such as `openedAt` |
| Privacy | The ID shows when something was made. Remember this when sharing or exporting data |
| Links to tabs | A mod's database can't enforce them, because tabs are in another file. Skip tabs that have gone |

**Names are not IDs.** People and agents type these, so they stay readable: a mod's folder (`vertical-tabs`), a place in `layout.json`, a data mod (`"bookmarks"`), a query, and a list such as `main`. Each mod's database is in a folder named after a GUID, so renaming a mod doesn't lose its data.

## Black boxes

| Box | Change |
|---|---|
| **Data mods** (new, `src/data_mods.rs`) | The only owner of requests that are waiting, kept results, and which data mods run. Knows nothing about tabs or SQLite |
| **Storage** (new in step 4) | The only box that knows SQLite |
| Mod runtime | Starts a mod that has no place, and stops it. Says which kind a mod is |
| Mod finder | Accepts `"type": "data"`, and lists every installed data mod |
| Core API | Offers `core/data`, different for each kind of mod |
| Change notifier | A key for a query's result |
| Live reload | Also watches data mods |
| Problem list | Problems of a data mod, which has no place |

## How results are kept

Rust keeps the latest result of each query in memory, in the data mods box. Nothing is saved to disk, and a result can always be made again by running the query.

Each is kept under **the data mod, the query and its arguments**. So `list({ folder: "Work" })` and `list({ folder: "Home" })` are two results, and two views that ask the same thing share one.

1. **First read:** nothing is kept yet. The view gets `loading`, and the query runs. Then the view draws again with the result.
2. **Later reads:** the view gets the kept result at once. No data mod code runs.
3. **Something changes:** the queries it could affect run again. Views keep the old result meanwhile, so nothing flickers.
4. **The new result is compared with the old one.** If it is the same, nothing is redrawn. If not, every view draws again, as in [stage 1](09-reactivity.md#build-it-in-three-stages).
5. **No view read it when it last drew:** it is forgotten.

| What changed | Queries that run again |
|---|---|
| An action of this data mod finished, also if it failed | All of this data mod's. Until step 4, the core can't see what an action changed |
| A tab | Only those of data mods that have read tabs since they started |
| The data mod's code was saved | All of this data mod's |

- **A new result never makes a query run again**, or it would loop forever.
- **Many changes at once cause one run.** If something changes while a query runs, it runs once more afterwards.
- From step 4, storage knows whether an action saved anything. If it didn't, no query needs to run.

## Order of work

Sizes: **S** is a day or two, **M** is several days to two weeks.

### Step 1: one data mod, two views, nothing saved (M)

Build `core/data`, the data mods box and the wrapper. Use `bookmarks` and two small views, as test mods only.

**Done when** the stage 1 list in [Reactivity](09-reactivity.md#what-must-be-proven) passes, except reloading, and 500 rows have been measured in the real app.

### Step 2: reloading and failures (S–M)

- Load the new version first. Stop the old one only if that worked. Requests wait meanwhile, and views keep the old result, marked `stale`.
- Give up on a request after 10 seconds. Don't run a query again by itself after an endless loop, until the mod is saved.

**Done when** a broken save changes nothing, and a missing, failing or stuck data mod never breaks a view.

### Step 3: tools for agents (S)

- `config-problems` and `check` include data mods, with your own file names.
- Errors in a mod's own `async` code. Today, one that nobody catches is lost, except inside `cx.spawn`. Either report them all, which probably needs a patched gpui-shell, or have the guide and `check` insist on `cx.spawn`.
- Types for `core/data`, and a section in the mod-writing skill.
- A firm rule in that skill: **never put heavy work in a view mod**, with the table [above](#heavy-work-goes-in-data-mods).

**Done when** an agent writes a data mod and a view for it, without help.

### Step 4: save data mods' data (M)

**Decided: a simple key/value store.** The key is an ID from the browser, and the value is any JSON object. A data mod never describes tables or writes SQL.

```js
import { saveItem, getItem, getAllItems, deleteItem } from "core/data";

const saved = await saveItem({ type: "bookmark", title: "GitHub", folder: "Work" });
// { id: "0198c5f2-…", type: "bookmark", title: "GitHub", folder: "Work" }

await saveItem({ ...saved, folder: "Home" });   // has an id, so it replaces the old one
await getItem(saved.id);
await deleteItem(saved.id);

// To find something, read everything and filter.
const items = await getAllItems();
const atHome = items.filter((item) => item.type === "bookmark" && item.folder === "Home");
```

- **A new item gets its `id` from the browser.** It is never used for anything else, in any mod. Saving with an ID that isn't in this mod's data is an error.
- `saveItem` and `deleteItem` also take several items at once. Then all of them are saved or none.
- `getAllItems` returns items in the order they were first saved.
- A mod with several kinds of item gives each a `type`. That is only a habit, and the browser doesn't look at it.

#### One table, the same for every mod

```sql
CREATE TABLE item (
  row   INTEGER PRIMARY KEY,
  id    BLOB NOT NULL UNIQUE CHECK (length(id) = 16),
  value TEXT NOT NULL CHECK (json_valid(value))
) STRICT;
```

The browser writes this, and it knows nothing about bookmarks or any other mod. Only `id` is indexed.

**This is meant for up to a few thousand items in each mod**, which covers tabs, folders and most bookmarks. Passing 1,000 small items to JavaScript takes 1 to 2 ms, and views use the [kept result](#how-results-are-kept), so it doesn't happen at every redraw. gpui-shell refuses more than 10,000 at once, so `getAllItems` must give a clear error then.

**History will need more**, such as finding items without reading them all. We decide how when we build it. A new column or index can be added without changing saved items or other mods.

#### No migrations

Mods have no schema, so there is none to migrate. But old items keep their old shape when a mod's code changes, so the guide for agents must say:

- **Add fields, and don't rename them or change what they mean.**
- **Expect old items to lack new fields**, such as `item.colour ?? null`.

#### Who owns what

Each data mod has a database file of its own, and only the storage box opens it. These functions are made separately for each mod, so Rust already knows who is calling. **A mod can't name a file or another mod**, so there is no way to ask for someone else's data. View mods don't get these functions.

The data belongs to the mod's name. So your copy of `bookmarks` uses the same data as the shipped one. Installing someone else's mod must refuse a name that is taken.

This stops mistakes, not attacks. Any program that runs as you can open the files.

`core.db` is different: Rust writes its tables, with real columns, because only Rust uses it. It also records which folder belongs to which mod.

SQLite runs on a thread of its own. Back up each file daily if it changed.

**Done when** bookmarks are still there after a forced quit, and one mod's backup can be restored without touching the others.

### Step 5: save tabs (M)

The same storage box, with `core.db` for tabs. Logins are [separate](#staying-logged-in), and never go in SQLite.

**Done when** you quit, open the browser again, and find every tab with the same ID.

### Step 6: `tab-organizer` (M)

Order, folders and pins, used by `vertical-tabs`. This is the real test, because it joins saved data with tabs that come and go. It needs no [hooks](#later-hooks): its query reads the open tabs, so it runs again when they change. A tab it has no saved place for goes at the end.

**It must work equally well for vertical and horizontal tabs**, although `horizontal-tabs` doesn't exist yet. It keeps an order, and never knows how that is drawn. See [the rules](07-core-mods.md#it-works-for-any-direction).

**Done when** order, folders and pins are still there after a restart, and a small horizontal test view shows the same list beside `vertical-tabs`, with no change to `tab-organizer`. A move in either shows in both.

## Later: hooks

**Not planned yet, and how they work is undecided.** A hook would let a mod run code when something happens, such as `onNewTab`. History needs this, because it must save each visit when it happens. [Commands, events and decisions](04-storage-and-data-mods.md#commands-events-and-decisions) has early ideas.

Nothing in the steps above depends on hooks.

## Later: off the UI thread

For now, data mods run on the UI thread, because gpui-shell can only run there. A slow or stuck one freezes the window, for up to 5 seconds. SQLite has its own thread from the start.

**Decided: only data mods will move. View mods stay on the UI thread.** gpui-shell runs them while GPUI draws, and long lists and text fields need answers at once. So [heavy work belongs in data mods](#heavy-work-goes-in-data-mods).

Data mods can move to a JavaScript engine of their own, on another thread or in another process. They draw nothing, so they don't need gpui-shell. Another process would also allow a real memory limit. **Mods shouldn't have to change**, if these stay true from step 1:

- Only plain data goes in and out of a data mod.
- Every request gets its answer later, never at once.
- A data mod can't import `gpui-kit` or `gpui-base`.
- Only the data mods box knows where they run.
- `getOpenTabs()` answers at once, so on another thread it must read a copy of the tabs that was sent along. Data mods must not expect it to be newer than their request.

**Do it when** a data mod's normal work makes the window stutter, or before running mods from people you don't trust.

## Staying logged in

**WebKit saves logins, not us.** A site keeps you logged in with a cookie. WebKit can save cookies and other site data in its own files, but for now we use its in-memory store (`nonPersistentDataStore` in `src/web.rs`). The work is mostly switching to its normal store (S).

| What | Who saves it | Where |
|---|---|---|
| Tabs | Us, in step 5 | SQLite, in `core.db` |
| Cookies and site data | WebKit | Its own files, in your macOS Library folder |
| Passwords | Nobody yet | Filling them in would be a separate feature |

- **This needs no SQLite and no data mods**, so it can be done before any step above.
- **Choose the final bundle ID first.** WebKit names its storage after it, so changing it later logs you out everywhere.
- **Cookies stay inside the web engine box.** We never copy them to SQLite, and mods can't read them.
- **Some sites will still log you out when you quit.** Their cookies last only until the browser closes, and WebKit doesn't save those. We accept this, because keeping them would mean storing them ourselves.

**Done when** you log in to a site that remembers you, quit, open the browser again, and are still logged in.

## Decisions to make first

| Question | Suggestion |
|---|---|
| Is `readFromDataMod` a good name? | Yes. `runDataModAction` is decided |
| Is `dev.changebrowse.browser` the final bundle ID? | Decide before logins are saved |
| Is a 5 second freeze acceptable for an endless loop? | For now. A shorter limit needs a patched gpui-shell |
