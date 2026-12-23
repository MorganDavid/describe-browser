# 11. Data mods: build plan

Written on 12 December 2026, after [testing](#what-we-tested) the riskiest part.

## Progress

| Step | Status |
|---|---|
| 1. [One data mod, one view, nothing saved](#step-1-one-data-mod-one-view-nothing-saved-m) | **Built** on 13 December 2026, and [tried by hand](#try-it-yourself) |
| 2. [Reloading and failures](#step-2-reloading-and-failures-sm) | **Built** on 13 December 2026 |
| 3. [Tools for agents](#step-3-tools-for-agents-s) | **Built** on 13 December 2026 |
| 4. [Save data mods' data](#step-4-save-data-mods-data-m) | **Built** on 13 December 2026 |
| 5. [Save tabs](#step-5-save-tabs-m) | **Built** on 13 December 2026 |
| 6. [`tab-organizer`](#step-6-tab-organizer-m) | **Built** on 13 December 2026 |
| [Staying logged in](#staying-logged-in) | **Built** on 13 December 2026 |

Update this table when a step is finished.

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

Something must wait for requests and pass them to the mod's functions. Rust can't offer JavaScript to a mod, and gpui-shell refuses files or links that lead outside a mod's folder. So the browser copies the mod's code to a temporary folder, adds [a small file that starts it](../src/core_api_for_mods/start_data_mod.js), and runs that. Errors are changed to name your file, not the copy. The copy is deleted when the browser quits, but not if it is stopped with Ctrl-C or crashes. Then macOS deletes it later.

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

This helps from step 1, because a query's result is kept. The work is done when [something it uses may have changed](#how-results-are-kept), not at every redraw. It does **not** stop a freeze until data mods [leave the UI thread](#later-off-the-ui-thread). Until then, a data mod should do long work in parts, with an `await` that really waits between them. **Nothing lets it wait yet:** timers come from `cx`, which a data mod doesn't get. `core/data` needs a function for this before a mod with heavy work is written.

## What mods look like

These are plain functions, as in `core/tabs`. They replace `useDatamod(...)` and `datamod(...)`, which need objects that Rust can't give to mods.

```js
// mods/bookmarks/main.js: a data mod
import { getAllItems, saveItem } from "core/data";

export default {
  queries: {
    async list({ folder } = {}) {
      const bookmarks = await getAllItems();
      return bookmarks.filter((b) => !folder || b.folder === folder);
    },
  },
  actions: {
    add: ({ url, title, folder = null }) => saveItem({ url, title, folder }),
  },
};
```

```js
// In a view mod
import { runAction } from "core/actions";
import { readFromDataMod } from "core/data";

// While drawing. Never waits, and draws again when the result changes.
const { status, data } = readFromDataMod("bookmarks", "list", { folder: "Work" });

// In a click. A promise, which fails if the action does.
await runAction("bookmarks.add", { url, title });
```

| Rule | Enforced by |
|---|---|
| A data mod can't read another data mod | It gets a different `core/data`, without `readFromDataMod`, and no `core/actions` |
| A query can't change tabs | The same refusal as in `render()`. It can't see a change that an `async` query makes after an `await` |
| A data mod can't draw | Importing `gpui-kit`, `gpui-base` or a similar module is an error with file and line |
| Arguments are one object | An error with file and line. A field that is `undefined` arrives as `null` |
| `readFromDataMod` works only while drawing | An error with file and line |
| A misspelled query or action | An error that lists the valid names |

### When an action fails

`runAction` returns a promise, and a failed action makes it fail. The view can catch that and show its own message:

```js
cx.spawn(async (cx) => {
  try {
    await runAction("bookmarks.add", { url, title });
  } catch (error) {
    this.message = `Could not save: ${error.message}`;
    cx.notify();
  }
});
```

| What went wrong | What the view gets |
|---|---|
| The action threw an error | That error, with the data mod's file and line |
| No such data mod or action | An error that lists the valid names |
| The data mod is broken and has no working version | An error that says so |
| The data mod froze | An error that says it [was stopped](#a-mod-that-freezes-is-stopped). Some changes may already have been made |

- **Every failed action goes in the problem list**, whether or not the view catches it. It shows above the view that asked, and in `config-problems`. Rust must add it, because gpui-shell says nothing about a failed promise that nobody catches (tested on 13 December 2026).
- **Throw only when something is broken.** For an expected outcome, such as "already bookmarked", return a value that says so. Then it isn't listed as a problem.
- **Nothing is tried again by itself**, because an action that ran twice could add two bookmarks.
- **Changes made before the error stay.** An action can save several items in one call. Then either all of them are saved or none.
- **The data mod keeps running**, unless it froze, and other views don't notice.

### A mod that freezes is stopped

**Decided and built on 13 December 2026.** One rule for every kind of mod, and for everything the browser waits for: **a mod that takes too long is stopped. The first time, it is started again by itself. If it freezes again, it stays stopped until its code is saved or the browser starts again.**

- **Code that runs for too long:** use gpui-shell's own time limits, unchanged. It already interrupts the code and says why. We only add stopping the mod.
- **A query or action that never answers**, such as an `await` that never ends: gpui-shell doesn't notice this, so we add one timer. It starts when the data mod gets the request, and ends after 10 seconds.

#### The first time, it is started again

- **The limit is one number in one place**, such as `RESTARTS_AFTER_A_FREEZE = 1`. It can become a setting when the browser has settings.
- **Only freezes within 10 minutes of each other count.** Otherwise a mod that froze once a day would be stopped for good on the second day. Saving its code also starts the count again.
- **It is still listed as a problem**, with a note that the mod was started again. The window shows nothing.
- **Queries run again** when a view next draws. **Actions don't**, because some of their changes may already have been made. They fail, so the view can say so.
- **A freeze while loading isn't tried again.** The same code would most likely freeze again, for another 10 seconds.
- An endless loop in a query freezes the window twice, for 5 seconds each, before the mod is stopped for good.

#### What happens when a mod is stopped

The first three are for a mod that stays stopped. The last three are true for any freeze.

- **You see a short message**, above the view that froze or above each view that uses the data mod: "Mod frozen: bookmarks stopped responding and was shut down. For details, ask your agent to run `describe-browser config-problems`."
- **The problem list has the details:** which mod, what it was doing (such as "the query `list`"), and the file and line if known. An `await` that never ends has no line.
- **Queries get the status `error`**, and keep their last result. None needs a rule of its own about when to run again, because a stopped mod runs nothing.
- **Actions that were asked for fail at once**, with the same error.
- **What a data mod had only in memory is lost.** What it saved is still there.
- **If a new version freezes while loading**, the old one keeps running, as with any broken save.

No mod can wait for something slow yet, such as a download, so 10 seconds is plenty. Look at the limit again when one can.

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
| Who makes them | The browser. Saving an item without an `id` gives it one. `newId()` is for things inside an item |
| What isn't a GUID | Refused as an `id`, with an error. Other versions are accepted, so data can be imported |
| Order | **Never sort by ID.** Clocks change, and imported IDs are older or random. Save a time, such as `openedAt` |
| Privacy | The ID shows when something was made. Remember this when sharing or exporting data |
| Links to tabs | A mod's database can't enforce them, because tabs are in another file. Skip tabs that have gone |

**Names are not IDs.** People and agents type these, so they stay readable: a mod's folder (`vertical-tabs`), a panel in `layout.json`, a data mod (`"bookmarks"`), a query, and a list such as `main`. Each mod's database is in a folder named after a GUID, so renaming a mod doesn't lose its data.

## Black boxes

| Box | Change | Built |
|---|---|---|
| **Data mods** (new, `src/data_mods.rs`) | The only owner of requests that are waiting, kept results, and which data mods run. Knows nothing about tabs or SQLite | Yes |
| **Storage** (new, `src/storage.rs`) | The only box that knows SQLite | Yes |
| **Tab saver** (new, `src/tab_saver.rs`) | Puts the tabs back at the start, and saves them after each change | Yes |
| Browser | Tabs can exist without a page, which loads when the tab is shown | Yes |
| Web engine | Keeps cookies and site data on disk, through WebKit | Yes |
| Mod runtime | Starts a mod that has no panel, and stops it. Says which kind a mod is | Yes |
| Mod finder | Accepts `"type": "data"`, and lists every installed data mod | Yes |
| Core API | Offers `core/data`, different for each kind of mod | Yes |
| Change notifier | A key for a query's result | Yes |
| Live reload | Also watches data mods, and starts a mod that froze again, once | Yes |
| Problem list | Problems of a data mod, which has no panel | Yes |

## How results are kept

Rust keeps the latest result of each query in memory, in the data mods box. Nothing is saved to disk, and a result can always be made again by running the query.

Each is kept under **the data mod, the query and its arguments**. So `list({ folder: "Work" })` and `list({ folder: "Home" })` are two results, and two views that ask the same thing share one.

1. **First read:** nothing is kept yet. The view gets `loading`, and the query runs. Then the view draws again with the result.
2. **Later reads:** the view gets the kept result at once. No data mod code runs.
3. **Something changes:** the queries it could affect run again. Views keep the old result meanwhile, so nothing flickers.
4. **The new result is compared with the old one.** If it is the same, nothing is redrawn. If not, every view draws again, as in [stage 1](09-reactivity.md#build-it-in-three-stages). After a reload, views always draw again.
5. **No view read it when it last drew:** it is forgotten, the next time something changes.

| What changed | Queries that run again |
|---|---|
| An action of this data mod finished, also if it failed | All of this data mod's, because the core doesn't know what an action changed |
| A tab | Only those of data mods that have read tabs since they started |
| The data mod's code was saved | All of this data mod's |

- **A new result never makes a query run again**, or it would loop forever.
- **Many changes at once cause one run.** If something changes while a query runs, it runs once more afterwards.
- An action that saves nothing also makes the queries run again. Skipping that would save little, and a data mod can also keep things in memory.

## Order of work

Sizes: **S** is a day or two, **M** is several days to two weeks.

### Step 1: one data mod, one view, nothing saved (M)

**Built.** See [the result](#built).

Build `core/data`, the data mods box and the wrapper. Try them with two test mods, which don't ship with the browser:

| Mod | Type | Does |
|---|---|---|
| `bookmarks` | Data | Keeps the bookmarks. In step 1 only in memory |
| `bookmarks-panel` | View | "Bookmark this page" at the top, and below it every bookmark, with a button to remove it |

**To test sharing, `bookmarks-panel` is in the layout twice, side by side.** Each panel runs its own copy, and they know nothing about each other. So a bookmark added in one must appear in the other.

#### Try it yourself

Step 1 includes a setup folder, `examples/bookmarks-test/`, with both mods and this `layout.json`. It shows two panels next to each other, between the tabs and the page:

```json
{ "row": [
  { "mod": "vertical-tabs", "size": 200 },
  { "mod": "bookmarks-panel", "id": "bookmarks-left", "size": 240 },
  { "mod": "bookmarks-panel", "id": "bookmarks-right", "size": 240 },
  { "pages": true }
] }
```

```sh
./run.sh --config examples/bookmarks-test     # your own setup isn't touched
```

| Do this | You should see |
|---|---|
| Click "Bookmark this page" in the left panel | The bookmark appears in both panels |
| Remove it in the right panel | It goes from both |
| Open another page, and bookmark it in the right panel | Both panels list it, in the same order |
| Quit and open the browser again | Every bookmark is still there. Until step 4, both were empty |

The automated tests use the same folder, so what you try is what they check.

**Done when** the stage 1 list in [Reactivity](09-reactivity.md#what-must-be-proven) passes, except reloading, and 500 rows have been measured in the real app, and you have tried the table above. Where that list says two views, use the two places.

- [x] The stage 1 list passes in automated tests, except reloading
- [x] 500 rows measured in the real app
- [x] The user has tried the table above, and it works

#### Built

Everything above, on 13 December 2026, with unpatched gpui-shell. The code is in `src/data_mods.rs`, `src/mod_runtime/copy_of_data_mod.rs` and `src/core_api_for_mods/`. How the boxes fit together is in the [map](architecture.html), under "You add a bookmark".

**500 rows, measured in the real app** (release build), with both panels on screen, so 1,000 rows. Every title changes each second:

| List | Draw the whole window | Of that, `render()` of one panel | From asking for the change to the new list in `render()` |
|---|---|---|---|
| Every row described | 38 ms | 4.6 ms | 3 to 56 ms |
| `uniform_list`, gpui-shell's virtual list | 5 ms | 0.6 ms | 5 to 12 ms |

A frame at 120 Hz is 8.3 ms. So data mods are fast enough, but **a long list must use the virtual list**. Most of the 38 ms is GPUI laying out rows that nobody sees.

**What step 1 doesn't do yet:**

- Actions start in the order they were asked for. Their promises may finish in a slightly different order, because gpui-shell sends each answer through other threads.
- A data mod has no way to wait, so it can't do long work in parts. No step covers this yet. See [heavy work](#heavy-work-goes-in-data-mods).
- **Not looked into:** the `uniform_list` panel used for measuring logged two errors, because its row function got an index with no row. Find out why before a shipped mod uses `uniform_list`.

### Step 2: reloading and failures (S–M)

**Built** on 13 December 2026. Also decided while building it:

- **A data mod gets one action at a time**, in the order they were asked for. An action reads an item, waits, and saves it. Two actions at once could overwrite each other's changes. A query that has no result yet may pass a slow action.
- A data mod that is added or removed while the browser is open starts or stops at once.
- **A view that freezes the first time it is drawn after a save isn't tried again**, because that is part of loading it.
- A file can't `await` anything outside a function, because nothing can arrive while it loads. The error says so.

- Load the new version first. Switch to it only if that worked, and then stop the old one. The old one gets every request until the switch, and the new one every request after it.
- **As soon as the new version takes over, its queries run and the views draw again with the new results.** Until those arrive, usually within milliseconds, the old results stay on screen, so nothing flashes "Loading".
- An action that the old version hasn't finished at the switch fails, with an error that says the mod was reloaded. It isn't run again, because some of its changes may already have been made.
- [Stop a mod that freezes](#a-mod-that-freezes-is-stopped), with one rule for loading, drawing, queries and actions.
- Then start it again by itself the first time. Build this last, because it is a reload that nobody asked for.

**Done when** a broken save changes nothing, a missing, failing or frozen data mod never breaks a view, a mod that freezes once is started again, and one that freezes twice is stopped, with a message in the window and the details in `config-problems`.

### Step 3: tools for agents (S)

- ~~`config-problems` and `check` include data mods, with your own file names.~~ Done in step 1.
- **A rule about `await` in the mod-writing skill:**

  > Put every `await` in a view mod inside `cx.spawn(async (cx) => …)`, and use the `cx` it gives you. Anywhere else, an error after the `await` is lost, and the old `cx` no longer works.

  - gpui-shell reports these errors only inside `cx.spawn`. Reporting the others needs a change in gpui-shell, so we don't do that now.
  - Two examples broke this rule, and are fixed. A test checks that the panel shows its message when an action fails.
- **Everything in `core/data` has types**, so `check` finds mistakes in names, arguments and results:
  - The browser lists every installed data mod in `reference/api/data-mods.d.ts`, at each start and whenever one comes or goes:

    ```ts
    interface InstalledDataMods {
      "bookmarks": typeof import("../mods/bookmarks/main.js").default;
    }
    ```
  - `readFromDataMod` takes its names, arguments and results from that list. `runAction` has a list of its own, `reference/api/actions.d.ts`, which also has the view mods.
  - A `DataMod` type checks a data mod's shape, such as `querys`. It needs `/** @satisfies {import("core/data").DataMod} */` above `const dataMod = {`. Right above `export default {`, TypeScript ignores it.
  - `check` asks the browser first, and checks the types afterwards. So the types of a mod you just added are there.
  - Mods describe their data and arguments in comments: `/** @type {{ id: string, title: string }[]} */`. Without one, those are `any`.
  - **Not solved:** using a function meant for the other kind of mod, such as `newId` in a view. That is still an error only when the mod loads.
- A section about data mods in the mod-writing skill, including those comments. It also says [how to handle old saved items](#no-migrations).
- A firm rule in that skill: **never put heavy work in a view mod**, with the table [above](#heavy-work-goes-in-data-mods).

**Done when** an agent writes a data mod and a view for it, without help.

Done on 13 December 2026: an agent with only the skill built a notes panel with a data mod. Its actions worked when run from code; nobody clicked it. What the skill lacked was added. It also missed a command that runs an action or a query from the terminal, which would be a good next step.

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

**This is meant for up to a few thousand items in each mod**, which covers tabs, folders and most bookmarks. Passing 1,000 small items to JavaScript takes 1 to 2 ms, and views use the [kept result](#how-results-are-kept), so it doesn't happen at every redraw. gpui-shell refuses more than 10,000 at once, so `getAllItems` gives a clear error then.

**History will need more**, such as finding items without reading them all. We decide how when we build it. A new column or index can be added without changing saved items or other mods.

#### No migrations

Saved items have no fixed shape, so there is nothing to migrate. But when you ask an agent for something new, such as a colour for each bookmark, the old bookmarks won't have one. **You should never have to know or decide anything about that.** So the mod-writing skill says this:

> Saved items have no fixed shape, and old ones lack any field you add later. Handle that yourself, and don't ask the user about migrations.
>
> - **Fill in missing fields in the data mod**, in one function that every query uses: `({ colour: null, ...item })`. Then no view has to know which items are old.
> - **Views must look right when a field is empty.** Show a default or nothing, never "undefined".
> - **Only add fields.** Never rename one, or change what it means. Add a new one instead, and fill it in from the old one.
> - **Keep fields you don't know** when you save an item: `saveItem({ ...item, colour })`.

#### Who owns what

Each data mod has a database file of its own, and only the storage box opens it. These functions are made separately for each mod, so Rust already knows who is calling. **A mod can't name a file or another mod**, so there is no way to ask for someone else's data. View mods don't get these functions.

The data belongs to the mod's name. So your copy of `bookmarks` uses the same data as the shipped one. Installing someone else's mod must refuse a name that is taken.

This stops mistakes, not attacks. Any program that runs as you can open the files.

`core.db` is different: Rust writes its tables, with real columns, because only Rust uses it. It also records which folder belongs to which mod.

SQLite runs on a thread of its own.

#### Where it is, and what can go wrong

```text
~/Library/Application Support/com.describebrowser.browser/
    core.db                        tabs, and which folder belongs to which mod
    mods/<GUID>/data.db            the items of one data mod
    mods/<GUID>/name.txt           that mod's name
    backups/core/2026-12-13.db     one for each day with changes; the newest 7 stay
    backups/mods/<GUID>/…
    other-setups/<name>-<GUID>/    the same again, for each other `--config` folder
```

| What happens | Result |
|---|---|
| A forced quit | Everything that an action had waited for is there. Tabs may miss the last 0.3 seconds |
| A damaged file | It is set aside, and the newest good backup is used. The window says so |
| A mistake you want to undo | Quit, and replace `data.db` with a backup from that day. It has everything from before that day's first change |
| The disk is full, or a mod saves more than 500 MB | The action fails with a clear error |
| The folder can't be used | The browser works, and the window says that nothing is saved |
| A second browser with the same setup | It doesn't open, because both would overwrite each other's data |
| Data from a newer version of the browser | It is left alone, with an error |

Also decided while building it:

- **Only an action can save**, until it has finished. Otherwise a query that saves would run again because of it, forever. Code that saves without `await` after its action has ended gets an error.
- **Other `--config` folders never use your real tabs and bookmarks.** Each has databases of its own, so trying out an example can't change yours. Logins are shared. Moving such a folder gives it new, empty data.
- Backups don't help against losing the whole disk, because they are on it. Time Machine includes all of these files.

**Done when** bookmarks are still there after a forced quit, an agent can add a field to bookmarks without breaking old ones or asking about them, and one mod's backup can be restored without touching the others.

### Step 5: save tabs (M)

**Built.** The same storage box, with `core.db` for tabs. Logins are [separate](#staying-logged-in), and never go in SQLite.

- **Only the tab on screen loads at the start.** The others have `live: "none"`, and load when you first show them. Their saved title and address are there at once.
- A tab keeps its saved title until its page has loaded, also without a connection.
- The start page opens only if there are no tabs.
- **If the saved tabs can't be read, they are never replaced.** The window says that tabs opened now aren't saved.
- **Not saved:** a tab's back and forward history, how far it was scrolled, and text typed in a page. WebKit can save the first two (`interactionState`). That is a good next step.

**Done when** you quit, open the browser again, and find every tab with the same ID.

### Step 6: `tab-organizer` (M)

Order, folders and pins, used by `vertical-tabs`. This is the real test, because it joins saved data with tabs that come and go. It needs no [hooks](#later-hooks): its query reads the open tabs, so it runs again when they change. A tab it has no saved place for goes at the end.

**It must work equally well for vertical and horizontal tabs**, although `horizontal-tabs` doesn't exist yet. It keeps an order, and never knows how that is drawn. See [the rules](07-core-mods.md#it-works-for-any-direction).

**Built**, in `mods/tab-organizer/`. What it offers is in [Core mods](07-core-mods.md#what-tab-organizer-offers).

- **Without it, `vertical-tabs` is a plain list**, and clicking still works. The same goes for when it fails or is slow.
- **Dragging has no picture of the tab under the mouse.** gpui-shell has no drag and drop for mods, so `vertical-tabs` builds it from mouse events, with a line that shows where the tab would go. Dragging from one mod to another isn't possible.
- **Places of closed tabs are kept**, for the newest 500. If the tabs can't be read one day, their arrangement isn't lost.
- **Not built:** lists, names for tabs, and folders in folders. Next and previous in this order came with the [shortcuts](15-shortcuts-plan.md).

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

**WebKit saves logins, not us.** A site keeps you logged in with a cookie. WebKit can save cookies and other site data in its own files, and since 13 December 2026 we let it. Every `--config` folder uses the same logins. Separate ones would be profiles, which are a feature of their own.

| What | Who saves it | Where |
|---|---|---|
| Tabs | Us | SQLite, in `core.db` |
| Cookies and site data | WebKit | Its own files, in your macOS Library folder |
| Passwords | Nobody yet | Filling them in would be a separate feature |

- **The bundle ID is now fixed:** `com.describebrowser.browser`. WebKit names its storage after it, and so do we. Changing it later logs you out everywhere and loses your tabs and bookmarks, unless we move the files.
- **Cookies stay inside the web engine box.** We never copy them to SQLite, and mods can't read them.
- **Some sites will still log you out when you quit.** Their cookies last only until the browser closes, and WebKit doesn't save those. We accept this, because keeping them would mean storing them ourselves.

**Done when** you log in to a site that remembers you, quit, open the browser again, and are still logged in.

## Decisions to make first

| Question | Suggestion |
|---|---|
| ~~Is `readFromDataMod` a good name?~~ | Yes, and step 1 uses it. `runDataModAction` became [`runAction`](15-shortcuts-plan.md#actions-from-view-mods), which runs any action |
| ~~Is `com.describebrowser.browser` the final bundle ID?~~ | It stays. It doesn't matter for an MVP |
| ~~Is a 5 second freeze acceptable for an endless loop?~~ | Yes. We keep gpui-shell's limits, because changing them needs a patch |
