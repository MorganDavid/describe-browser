# Tabs, storage, events, commands and data mods

Research date: 2026-12-12. Read-only study; nothing was built or run except reading source.

How to read this:

- **[F]** verified fact, with a file:line or a web source.
- **[I]** inference from those facts.
- **[R]** recommendation.

Source versions: `herdr-app` at `3b155aa7`, `gpui-kit` at `e4017e99`. Paths below start with the repo name. `herdr-app/crates/herdr-shell` is Herdr's fork of `gpui-kit/crates/shell`; the two differ (for example in `storage.rs`).

## The short version

1. The core owns a **flat set of tabs**, not an ordered, grouped or per-window list. It records identity, content, opener, times, sound and sleep state, and what is showing where. Order, pins, folders, spaces and names belong to mods.
2. **Creating** a tab and **placing** a tab are separate. The core creates at once. A mod decides placement, with a time limit and a core default.
3. Use **SQLite everywhere**: one `core.db`, plus one database file per mod. Mods get a small key-value API and a collections API, not raw SQL.
4. A data mod is a **headless service with one live instance** that implements a named, versioned interface such as `bookmarks@1`. `useBookmarks()` is a tracked read the core generates from that interface. Neither Herdr nor gpui-kit has this; it is the largest new piece.
5. Keep three things apart: **events** (it happened, no veto), **decisions** (ordered, first answer wins, time-limited) and **commands** (one owner, returns a result).
6. Do not copy Herdr's global `shared()` map as the way mods exchange data. Anyone can write any key, there is no schema or size limit, and Herdr's own mods already use it as a makeshift message queue.

---

## 1. What Herdr does

### 1.1 Spaces, tabs, panes

**[F]**

- A `Tab` holds id, name, a split tree of panes, focused pane, focus history, zoomed pane, `settled` time and unknown fields (`herdr-app/src/model.rs:13-29`). A `Space` owns an ordered `Vec<Tab>` and its selected tab (`model.rs:32-47`).
- Order therefore lives in the core model. `tab.move` changes it (`model.rs:202`), and `shift_tab` has to skip settled tabs because one mod may hide them (`model.rs:210-219`).
- Shared structure and this screen's view are separate. `Document` holds spaces, tabs and splits; `View` holds selection, focus, zoom, settled and attention (`herdr-app/src/mirror.rs:9-61`).
- Unknown fields are kept and written back, so an older build does not erase a newer build's data (`mirror.rs:22-24`, `35-37`).
- Structure is written with compare-and-set on a version. On conflict, the accepted document replaces the local one and the person sees a notice (`herdr-app/src/mirror_sync.rs:85-110`; `herdr-app/src/window.rs:2441-2476`). There is no merge (`herdr-app/defaults/AGENTS.md:104-105`).
- Ids are 128 random bits with a prefix (`model.rs:173-177`).
- A tab can hold a mod instead of a terminal: `tab.new {mod, props}` (`herdr-app/src/commands.rs:39-40`).
- Closing a tab removes it from the model and ends its terminals (`model.rs:436-451`, `window.rs:3709-3722`). Only closed *spaces* are remembered, as name and folder, at most 20 (`model.rs:454-466`). There is no reopen-tab command in `commands.rs`.
- Agent navigation order is published by the mod that shows the list, through `setAgentOrder`. The core drops entries that are gone and appends entries the list did not mention (`herdr-app/src/mods.rs:587-599`; `defaults/AGENTS.md:176-181`).

**Copy:** stable random ids, document/view split, unknown-field preservation, versioned writes, tab content that is not always the main kind, and "unlisted items are appended, never lost".

**Avoid:** one core-owned order, spaces in the core, split trees inside the tab record, and closing with no undo.

### 1.2 Commands

**[F]**

- One static table defines every command. Keys, menus, mods and the CLI all use it, and the docs are generated from it (`commands.rs:1-3`, `30-125`).
- Unknown arguments are rejected, and wrong-typed target ids are rejected *before* a "use the current one" default applies (`commands.rs:135-156`). Tests check that the agent guide names every command (`commands.rs:183-189`).
- The runner knows whether a person or a script asked. A person can get a prompt; a script gets an error (`window.rs:3474-3480`, `3521-3527`, `3662-3670`).
- But a command run by a mod is treated as the person's (`window.rs:4718` calls `run`, which passes `person: true`, `3462-3464`).
- Mods' `run()` returns `null`. It queues a request and cannot report success, failure or the new id (`mods.rs:1538-1553`; `defaults/herdr.d.ts:102`). The CLI does get a result.
- A mod's own command is a bare string delivered to `nextCommand()`, with no arguments and no reply (`mods.rs:1017-1030`, `1677-1680`). Only copies on screen receive it (`mods.rs:1023-1027`; `defaults/AGENTS.md:1165`). If several copies are shown, all act.

**Copy:** one registry, generated docs, strict arguments, explicit origin.

**Avoid:** `run()` without a result, string-only mod commands, commands that work only while a view is visible, and treating a mod as the person.

### 1.3 Live data

**[F]**

- The window publishes JSON snapshots (`spaces`, `agents`, `focused` and others). Reading one records a dependency for that mod copy. An unequal new value bumps a revision, and only copies that read that key redraw (`mods.rs:736-785`, `914-937`, `1007-1013`).
- Equal values do nothing (`mods.rs:762-776` and `667-670` for shared values).
- Recorded reads are kept until the copy unloads, not recollected on each render (`mods.rs:1007-1013`).
- Granularity is a whole key: one tab's change means a new `spaces` value.
- gpui-kit itself has no signals or dependency tracking; a view calls `cx.notify()` (`gpui-kit/docs/gpui-shell.md:1589-1602`). Herdr added the tracked reads in its host module.

**Copy:** tracked reads with equality checks. They are easy for agents to write.

**Change:** finer keys (`tab:<id>`, a query with its arguments), and recollect reads on each render.

### 1.4 Storage, shared state, recovery

**[F] Per-mod storage**

- `localStorage` is one JSON file per mod *and props* (`mods.rs:1799-1809`). Null props use `store.json`; other props use a hash in the filename.
- That hash comes from Rust's `DefaultHasher` (`mods.rs:1804-1806`). **[I]** Its algorithm is not promised to stay the same between Rust releases, so a toolchain update could orphan data. Changing a prop certainly does.
- Limits: 8 MiB a file, 4,096 keys, 1 MiB a value (`gpui-kit/crates/shell/src/storage.rs:41-44`).
- Values are strings, so every mod does its own `JSON.parse`, defaults and repair (`gpui-kit/docs/gpui-shell.md:2801-2806`; `herdr-app/defaults/mods/agents/main.js:89-93`).
- Each write rewrites the whole file. Herdr's fork also clones and re-encodes the whole map on every `setItem` (`herdr-app/crates/herdr-shell/src/storage.rs:163-180`, `359-396`); upstream gpui-kit has removed that cost for `setItem` but still writes the whole file (`gpui-kit/crates/shell/src/storage.rs:180-229`, `430`).
- Write ordering is careful: one write in flight, revision numbers rather than a dirty flag, and `flush()` as a durability barrier (`herdr-app/crates/herdr-shell/src/storage.rs:17-35`, `236-333`).
- Writes go to a temporary file, sync, rename, then sync the folder, with mode 0600 (`herdr-app/crates/herdr-shell/src/storage.rs:404-450`, `494-509`).

**[F] Shared state**

- `shared(key)`/`setShared(key, value)` is one map in `shared.json` (`mods.rs:601-616`, `1645-1659`). There is no owner, schema, size limit or delete call.
- Every set encodes the *entire* map on the UI thread before handing it to the writer thread (`mods.rs:667-679`). Bursts write only the newest snapshot (`mods.rs:691-706`).
- This path uses `persist::write_atomic`, which renames but never syncs (`herdr-app/src/persist.rs:24-49`). **[I]** A process crash is safe; a power loss is less protected than `localStorage`.
- Herdr's mines game passes commands by writing `{cmd, t: Date.now()}` to a shared key, and the receiver compares timestamps (`defaults/mods/win98/mines.js:28`, `131`, `181`). This is a message queue built from missing parts.
- The picker stores colours by space id in shared state and prunes old ids itself (`defaults/mods/picker/main.js:18-30`). The tabs mod keeps a per-space `panels` object that it never prunes in the code read (`defaults/mods/sheet-tabs/main.js:46`, `96-99`). **[I]** This is the case for attached data with a core-managed lifetime.

**[F] Damage handling is inconsistent**

| File | When damaged |
|---|---|
| `shared.json` | Renamed to `shared.json.corrupt-<time>`, starts empty. If it cannot be renamed, saving is disabled (`mods.rs:639-665`; test at `2401`) |
| a mod's store | Every access throws; nothing is set aside (`herdr-shell/src/storage.rs:140-155`, `197-225`) |
| `view.json` | Ignored without a message (`window.rs:722`) and later overwritten (`1449-1458`) |
| `settings.json` | Error reported, old values kept, the file is not overwritten (`window.rs:1079-1094`, `1164-1176`) |

**Copy:** never overwrite what could not be read; say so; the revision and flush design; sync before rename.

**Avoid:** several policies for the same problem, and no automatic backup in any of them.

**[F] Reset.** `app.reset` sets aside the shown layout and `keys.json`, then restores defaults (`window.rs:4691-4712`). It does not touch mod folders, mod stores or `shared.json`. **[I]** It cannot recover from a damaging data mod.

### 1.5 Settings

**[F]** `settings.json` is a file people and agents edit. App changes are merged into the latest raw file with a compare-and-retry loop (`herdr-app/src/settings.rs:908-937`). One invalid field rejects the file, though two important choices (updates, telemetry) are read separately (`settings.rs:810-845`).

**[R] Copy the split between three kinds of state:**

| Kind | Who edits it | Where |
|---|---|---|
| Intent: settings, keys, layout, interceptor order, chosen providers | people and agents | plain JSON files |
| Content: bookmarks, history, folders | mods | SQLite |
| Screen state: scroll position, collapsed rows | mods | the mod's key-value store |

### 1.6 Limits in gpui-kit that shape the design

**[F]**

- One runtime has one JavaScript context (`gpui-kit/crates/shell/src/engine/quickjs/mod.rs:1461`, `1688`) and "one VM hosts several plugins", with the main built-in prototypes frozen (`gpui-shell.md:3337`).
- No background JavaScript: no Worker; script runs on the main thread (`gpui-shell.md:1740-1745`).
- A mod can import only its own files, declared Git packages and host modules, not another mod's files (`engine/quickjs/mod.rs:5597-5640`, `5690-5703`).
- Git packages are copies of *code*, not a live shared instance (`gpui-kit/crates/shell/src/dependencies.rs:17-19`, `71-160`).
- Host functions exchange plain data only and must not re-enter the engine (`gpui-kit/crates/shell/src/host_modules.rs:63-86`). Depth is limited to 16 and arrays to 10,000 items (`engine/quickjs/host_modules.rs:81-88`).
- Authority is a field of the current call frame, not of the function (`gpui-kit/crates/shell/src/policy.rs:34-39`). **[I]** So if mod B directly called a function object from mod A, A's code would run with B's storage and permissions. Cross-mod calls must be dispatched by the core under A's policy.
- A plugin's entry is a view and loading needs a window (`gpui-kit/crates/shell/src/plugin.rs:1368`, `1740-1747`). There is no headless plugin and no command or panel registration (`gpui-shell.md:3285-3295`). Herdr's nearest precedent is `link.js`, a named export called without a view, though its call still takes a window (`mods.rs:1811-1833`; `herdr-shell/src/engine/quickjs/mod.rs:1576-1584`).
- Time budgets are 2 s for render, 5 s for an event or task and 10 s for module loading, and are private to the crate (`engine/quickjs/sandbox.rs:751-795`). There is deliberately no heap limit (`sandbox.rs:671-678`). An endless loop is stopped and scripts cannot catch the stop (`gpui-shell.md:3434-3440`).
- Neither repo's `Cargo.lock` contains rusqlite, redb or sled.

---

## 2. Tabs

### 2.1 What other browsers record

**[F]**

- Chrome's `Tab` carries `active`, `audible`, `mutedInfo`, `discarded`, `frozen`, `lastAccessed`, `openerTabId`, `pendingUrl`, `index`, `pinned`, `groupId`, `splitViewId` and `windowId` ([Chrome tabs API](https://developer.chrome.com/docs/extensions/reference/api/tabs)). Ids are unique only within a browser session.
- `openerTabId` exists only while the opener is open. In Firefox it must also be in the same window ([MDN tabs.Tab](https://developer.mozilla.org/en-US/docs/Mozilla/Add-ons/WebExtensions/API/tabs/Tab)). **[I]** An extension can lose the ancestry.
- Chromium's session file saves navigation entries, window and index, pinned, group, split, last active time, a tab GUID, and extra key-value data on tabs and windows ([session_service_commands.cc](https://github.com/chromium/chromium/blob/main/components/sessions/core/session_service_commands.cc), `kCommandLastActiveTime`, `kCommandSetTabGuid`, `kCommandAddTabExtraData`; [session_types.h](https://github.com/chromium/chromium/blob/main/components/sessions/core/session_types.h)). I checked `main` on the research date.
- Firefox lets an extension attach values to a tab with `sessions.setTabValue()`. They can be read after the tab is closed and restored; MDN gives "which group a tab is in" as the example ([MDN sessions](https://developer.mozilla.org/en-US/docs/Mozilla/Add-ons/WebExtensions/API/sessions)). Only the extension that set a value can see it ([MDN setTabValue](https://developer.mozilla.org/en-US/docs/Mozilla/Add-ons/WebExtensions/API/sessions/setTabValue)).

**[I]** Chrome added fields for groups and splits one at a time because the tab strip is built in. We can avoid that by never putting arrangement in the core.

### 2.2 The smallest core record

Test for each field: *if every mod were unloaded while this happened, could a mod find it out later?* If not, and several mods would want it, the core records it.

```ts
interface Tab {
  readonly id: TabId;              // random, permanent, never reused, same after restart and reopen
  readonly profile: ProfileId;     // which cookie store; cannot change after creation
  readonly private: boolean;
  content: TabContent;

  // Facts only the core sees
  readonly openedAt: number;
  readonly openedBy: "user" | "page" | "mod" | "external" | "duplicate";
  readonly openedByMod?: ModId;
  readonly openerId?: TabId;       // kept even after the opener closes
  lastViewedAt?: number;           // absent: opened in the background, never seen
  closedAt?: number;               // present: in the closed list

  // Live state, not trusted after a restart
  live: "none" | "loading" | "ready" | "asleep" | "crashed";
  audible: boolean;
  muted: boolean;
  capturing: ("camera" | "microphone" | "screen")[];
}

type TabContent =
  | { type: "web"; url: string; pendingUrl?: string; title: string; icon?: IconRef;
      canGoBack: boolean; canGoForward: boolean }
  | { type: "mod"; mod: ModId; view: string; props: Json; title: string; icon?: IconRef }
  | { type: string; [unknown: string]: Json };   // kept and shown as "needs <type>"
```

The core also keeps a private, opaque back/forward state for each web tab. Mods never see it.

**Define `lastViewedAt` exactly.** Set it when the tab becomes visible in an active window and again when it stops being so. Otherwise a tab watched for three hours looks three hours old.

| Fact | Owner | Why |
|---|---|---|
| id, profile, content | core | identity, safety, starting the engine |
| openedAt, openedBy, opener | core | happens once; a mod may not be loaded |
| lastViewedAt | core | needs window and focus truth |
| audible, muted, capturing, asleep, crashed | core | engine facts |
| custom name | mod | a personal label; keep `content.title` true |
| pinned, folder, group, space, colour, snooze, notes | mod | arrangement and opinion |
| order | mod | different for every list |
| "stale", "unread", "inactive" | mod | derived from the facts above |
| visit counts, time spent | mod | derived from events |

### 2.3 Operations

```ts
tabs.open({ content, background?, openerId?, profile? }): Promise<TabId>
tabs.close(ids): Promise<{ undo: UndoToken }>
tabs.reopen(id)                     // same id, same attached data
tabs.duplicate(id)
tabs.navigate(id, url); tabs.back(id); tabs.forward(id); tabs.reload(id)
tabs.sleep(id); tabs.wake(id); tabs.mute(id, bool)
tabs.show(id, slot?)                // put it in a content area and focus it
tabs.forget(ids)                    // remove from the closed list for good

useTab(id); useTabs(filter?); useClosedTabs(); useShown()   // tracked reads
```

There is no `move`, `pin`, `group` or `next`.

- **Next/previous tab** is a mod command, because only a visible list knows what "next" means. The core's own fallback is most recently viewed, which needs no order.
- Close accepts a list, so "close tabs to the right" is one change with one undo.
- `useTabs()` should notify at tab level. A title change in one tab must not produce a new value for 300 others.

### 2.4 Where order lives

**[R] Each list owns its order.** The tabs mod that owns a list stores the order as tab ids. Two lists showing different subsets have two independent orders.

If two views must agree (a sidebar and a top bar showing the same folders), neither view owns the order. A data mod such as `organizer@1` owns the tree of spaces, folders and tab positions, and both views read it.

Rules to ship as one small helper, `arrange(savedIds, openTabs)`:

1. Moves are relative: `move(tab, { after: otherTab })`. An index is wrong when a filter hides rows; Herdr's `shift_tab` shows that problem (`model.rs:210-219`).
2. Tabs the list has never seen are placed by its rule (after the opener, at the end), never dropped. This copies `agent_order` (`mods.rs:587-599`).
3. Closed ids are hidden but keep their place until the core forgets the tab. Reopening then returns the tab to the same spot.
4. Every list that filters must show a count or a way to reach the rest. The core's recovery screen always lists every open tab.

### 2.5 Attaching data to a tab

**[R]** Give each mod a private namespace on each tab:

```ts
const note = useTabData(tabId, "note");
await tabs.setData(tabId, "note", { text: "read this later" });
```

| Event | What happens |
|---|---|
| navigate | data stays (it belongs to the tab, not the page) |
| close | kept with the closed tab |
| reopen | returns with the same tab id |
| restart | kept |
| duplicate | not copied; the `tab.opened` event names the source, so a mod can choose |
| forgotten from the closed list | deleted by the core |
| mod reloaded or disabled | kept |
| mod uninstalled | goes to the mod's 30-day trash with its other data |
| private tab | memory only |

Limit: 64 KiB per mod per tab. Larger data goes in the mod's own database keyed by tab id; the mod then handles `tab.forgotten`.

Other mods cannot read this data directly. To share "pinned", publish it through an interface (section 4).

Keep closed tabs for 30 days or the latest 1,000, whichever is smaller; make it a setting. These numbers are a starting proposal, not measured.

### 2.6 Should tabs be generic over content?

**[R] Yes in the record, no in the first feature set.**

- Use the tagged `content` union from the start. History, settings and downloads can be ordinary tabs drawn by mods, which the "everything is a mod" idea needs.
- Ship only `web` and `mod`. A terminal can later be another host-provided content type.
- Keep an unknown type as data and show a placeholder. Uninstalling a mod must not delete its tabs.
- Web-only operations must fail clearly on other types.
- **One tab holds one content.** Splits are an arrangement of visible content areas, so they belong to a layout mod. Herdr puts the split tree inside the tab (`model.rs:17`) because a terminal tab is a group of terminals. A web tab is not.

### 2.7 Windows

**[R]**

- Tabs belong to a profile, not to a window. A window has an id, bounds, a layout and content slots. The core records `slot -> tab`.
- A live page is one native view, so it can be in one slot at a time. Showing it elsewhere moves it; the old slot shows a "shown in another window" placeholder. **[I]** This follows from native views; confirm it with the engine research.
- "Each window has its own tabs" and "all windows share one list" become two tabs-mod behaviours. The mod stores a window id in its own data.
- Closing a window does not silently close tabs. The window's list mod decides through the `window.close` decision; with no answer, tabs stay open and appear in the remaining window. **[I]** People used to Chrome expect closing a window to close its tabs, so the shipped tabs mod should do that, with undo.
- Keep window arrangement separate from tab facts, as Herdr separates `View` from `Document`.

---

## 3. Storage

### 3.1 Options compared

| Option | Good | Bad | Verdict |
|---|---|---|---|
| One JSON file per mod (Herdr) | readable, simple | whole-file rewrite, 8 MiB limit, no queries | fine for settings only |
| One shared JSON map (Herdr) | trivial to use | no owner, schema or limit; one bad writer affects all | reject |
| One SQLite file for everything | one backup, cross-mod transactions | one mod can fill, lock or damage everyone's data | reject |
| SQLite, `core.db` plus one file per mod | isolation, quota, easy backup and uninstall, large data | more files; no transaction across mods | **recommend** |
| Raw SQL for mods | flexible | harder change tracking, limits and migrations; more ways for an agent to go wrong | later, if ever |

Cross-mod transactions should not exist: a mod changes another's data only by asking it.

### 3.2 API

```js
// settings-sized data: in memory, synchronous, safe in render
kv.get("sort", "newest");
kv.set("sort", "oldest");
useKv("sort", "newest");

// collections: JSON documents with declared indexes
const db = openDb({
  version: 2,
  collections: {
    visits: { key: "id", indexes: ["at", "url"], search: ["title", "url"] },
  },
  migrate(from, db) { /* one step at a time */ },
});

const page = await db.visits.query({ index: "at", from: start, desc: true, limit: 100, after: cursor });
await db.visits.search("gpui", { limit: 20 });
await db.write([                       // all or nothing
  db.visits.put(visit),
  db.visits.delete(oldId),
]);
await db.visits.update(id, (v) => ({ ...v, title })); // retries if it changed

const { data, status } = useQuery(() => db.visits.query({ ... })); // tracked read
```

Choices and reasons:

- **No open-ended transaction callback.** A script could hold it across an `await`. An atomic list of writes plus a checked `update` covers the common cases. One service per mod also means one writer.
- **All database work runs on a storage thread**, with paged results. The 10,000-item bridge limit already rules out returning a full history.
- **Values are JSON, not strings.** Reject functions, cycles and `undefined` with the path to the bad value.
- **Writes are confirmed when committed.** `kv.set` updates memory at once and is saved in the background; `await kv.flush()` waits.
- **Change tracking by collection.** A commit notifies queries that read the changed collection, at most once per frame. Compare results and skip equal ones.

### 3.3 Rules

| Topic | Recommendation (starting values) |
|---|---|
| Limits | kv: 1 MiB total. Document: 1 MiB. Query: 1,000 rows a page. Mod database: warn at 100 MiB, stop writes at 500 MiB unless the manifest asks for more and the person agrees |
| Why limits | Chrome uses 10 MB for `storage.local` without `unlimitedStorage` ([Chrome storage](https://developer.chrome.com/docs/extensions/reference/api/storage)). Trusted mods need more room, but a loop must not fill the disk |
| Durability | WAL mode. `synchronous=FULL` for `core.db`; `NORMAL` for mods. SQLite says `NORMAL` in WAL stays consistent but may lose the latest commits after power loss ([SQLite pragmas](https://www.sqlite.org/pragma.html)) |
| macOS | `fullfsync` is off by default per the same page. Decide whether `core.db` turns it on after measuring. Bundle SQLite so the behaviour is known |
| Migrations | Whole-number version. Back up, then migrate in one transaction. On failure, roll back and keep the old mod version running |
| Downgrades | Data newer than the code: do not start, do not write. Offer to restore the matching backup |
| `check` | Run against a *copy* of the real data so migrations are tested. Herdr's check uses empty shared state (`mods.rs:1751-1756`), which cannot find a bad migration |
| Backups | Daily when changed, before each migration and before each mod update; keep 7. Use `VACUUM INTO` or the backup API; SQLite warns that copying a live file can corrupt the copy ([How to corrupt](https://www.sqlite.org/howtocorrupt.html)) |
| Damage | `quick_check` after an unclean exit. If damaged: set the file aside, restore the latest good backup, tell the person what was lost |
| Uninstall | Move code and data to a 30-day trash. "Delete now" is a separate choice. Chrome deletes local data on removal; reversible is better when an agent may be the one uninstalling |
| Identity | Key data by a permanent install id, not the folder name, so a rename does not lose data and a stranger's mod with the same name does not inherit it |
| Secrets | `secrets.get/set`, stored in macOS Keychain. Never in kv, backups, exports, logs or agent output |
| Export | Every mod database exports to JSON Lines. People should be able to leave, and agents can inspect it |
| File access | Keep the database folder outside every mod's file permissions. Herdr grants each mod write access to the whole app home (`mods.rs:1740-1742`), which includes other mods' stores |

**Secrets are only as separate as the mods are.** With every mod in one JavaScript context, separation depends on frozen built-ins and careful dispatch. Do not promise that one mod is safe from a hostile one until that is tested.

### 3.4 Full history in a mod

**[I]** 200 visits a day for five years is 365,000 rows. At roughly 400 bytes each with indexes that is about 150 MB. SQLite handles this; a JSON store does not. This is arithmetic, not a measurement.

- Never publish "all history". Expose `search()`, `recent()` and `forUrl()`, each paged.
- Icons live in a core cache shared by all mods, keyed by hash; mods keep an `IconRef`.
- **[R]** Page text search and thumbnails are separate mods with their own files, so deleting one does not touch history.

---

## 4. Data mods

### 4.1 Shape

A mod has up to two parts:

- `service.js`: **headless, one instance per profile**. Owns data, commands, event handlers and the exported interface.
- `view.js`: drawn zero, one or many times. Holds only screen state.

This fixes Herdr's weak point, where commands reach only shown copies and several shown copies all act.

```json
{
  "id": "bookmarks",
  "service": "service.js",
  "provides": ["bookmarks@1"],
  "uses": { "organizer@1": "optional" },
  "views": { "manager": { "entry": "manager.js", "title": "Bookmarks" } },
  "commands": {
    "add": { "title": "Bookmark this page", "args": { "url": "string?", "folder": "string?" } }
  }
}
```

The manifest is readable without running code, as in gpui-kit's `discover` (`plugin.rs:1673-1684`). The palette, the dependency check and agents all depend on that.

### 4.2 The interface

An interface is separate from any mod that implements it:

```
interfaces/bookmarks@1/
  index.d.ts      the contract, with comments
  contract.js     checks any provider must pass
```

```ts
// interfaces/bookmarks@1/index.d.ts
export interface Bookmark { id: string; url: string; title: string; folder: string | null; createdAt: number }

export interface Bookmarks {
  queries: {
    list(q?: { folder?: string | null; limit?: number; after?: string }): Page<Bookmark>;
    forUrl(url: string): Bookmark | null;
  };
  actions: {
    add(b: { url: string; title: string; folder?: string | null }): Bookmark;
    remove(id: string): void;
    move(id: string, to: { folder?: string | null; after?: string }): void;
  };
  transfer: { export(after?: string): Page<Bookmark>; import(items: Bookmark[]): void };
}
```

### 4.3 Using it

```js
import { useBookmarks, bookmarks } from "mods/bookmarks@1";

render(cx) {
  const { data, status } = useBookmarks({ folder: null });
  if (status === "missing") return div().child("Install a bookmarks mod to see bookmarks.");
  return v_flex().children((data?.items ?? []).map((b) =>
    div().id(b.id).child(b.title).on_click(() => tabs.open({ content: web(b.url) }))));
}

// in an event handler
await bookmarks.add({ url, title });
```

What happens:

1. The core resolves `mods/bookmarks@1` to a generated module. It **always resolves**, even with no provider. A missing mod must not break the importing mod's load.
2. `useBookmarks(q)` is a tracked read of `(bookmarks@1, list, q)`. First call: `{ status: "loading" }`, and the core starts the service if needed.
3. The core calls the provider **under the provider's own policy, time budget and error report**, never the caller's. Section 1.6 explains why a direct function call is wrong.
4. The result is plain data, frozen, cached once and shared by all readers.
5. While a query runs, the core records which collections it reads. A commit to one of them reruns the query. Equal result: nothing redraws.
6. Reads are recollected on every render. When nobody reads a query, its cache goes after a short delay.

`status` is `loading`, `ready`, `missing` or `error`. During a provider reload, readers keep the last data, and draw again when the new version has answered.

`useX()` here is **not a React hook**: no call-order rule, no state. The agent guide must say this near the top, because models will assume React. gpui-kit warns about the same expectation (`gpui-shell.md:1597-1602`).

### 4.4 Types and agents

- Write installed interfaces into each mod's generated types, as Herdr does with `herdr.d.ts`.
- `app interfaces` prints each interface, its provider, its users and whether its contract checks pass. Agents should read this before writing a new data mod.
- TypeScript does not check at run time. The contract checks run in `check` and when a provider is chosen.

### 4.5 Versions, replacement and failure

| Case | Behaviour |
|---|---|
| Compatible change | add optional fields or new queries; the major version stays |
| Breaking change | `bookmarks@2`; a provider may serve `@1` and `@2` together |
| Two providers installed | one is chosen in a settings file. Installing another never switches silently |
| Replacing a provider | check the contract, start the new one, offer `export` to `import` keeping ids, compare counts, switch, keep the old data |
| Required provider missing | the mod is listed as waiting, with "Choose a bookmarks mod"; other mods run |
| Optional provider missing | the mod runs and reads return `missing` |
| Provider reload | stop old, start new, run waiting calls. If the new one fails, restart the last good version |
| Call in flight at reload | rejected as `reloaded`; not repeated automatically, because it may have already run |
| Cycle between services | refused at load, showing the path `a -> b -> a`. Views may depend on any service |
| Slow or failed action | 5 s limit, named error to the caller; the provider gets the report |

**Reload order matters.** Old and new instances must not write the same database together.

### 4.6 One provider, or many contributors?

Some needs are not "who provides X" but "everyone who has some X": address bar suggestions, context menu items, palette entries, settings pages, new-tab widgets. Make this a second concept, **contributions**: a named list with many entries in an order the person controls. Trying to force address bar suggestions into a single-provider interface would make history and bookmarks mods compete.

### 4.7 Facts the core must emit

For history and similar mods to exist outside the core:

| Event | Contents |
|---|---|
| `navigation.committed` | id, tab, document id, url, redirect chain, referrer, cause (`typed`, `link`, `reload`, `back_forward`, `form`, `restore`, `mod`), user gesture, replaced entry, time |
| `navigation.url_changed` | same document, new URL (`pushState`, hash) |
| `navigation.finished` / `failed` | status or error, time |
| `page.title_changed` / `icon_changed` | document id, value |
| `tab.opened` / `shown` / `hidden` / `closed` / `reopened` / `forgotten` | with the cause |
| `tab.audio_changed`, `tab.capture_changed`, `tab.crashed`, `tab.slept`, `tab.woke` | |
| `download.started` / `progress` / `finished` / `failed` | |
| `window.opened` / `focused` / `closed`, `app.idle` / `active` / `sleep` / `wake` / `quitting` | |
| `data.clear_requested` | time range and kinds; history-like mods must act and confirm |

**[F]** Chrome's history and navigation APIs use most of these: transition types, referring visit, redirect and address-bar qualifiers, document id and separate same-document events ([history](https://developer.chrome.com/docs/extensions/reference/api/history), [webNavigation](https://developer.chrome.com/docs/extensions/reference/api/webNavigation)).

**[R] Two extra needs:**

- **A short delivery log.** If the history mod is reloading or crashed, its visits are otherwise lost for good, and only the core can prevent that. Keep `navigation.committed`, title changes and finished downloads in `core.db` for at most 7 days or 50,000 entries, only while some mod subscribes. Delivery can repeat, so each event has an id and the mod ignores ones it has. Clearing browsing data clears this log too.
- **Private tabs emit nothing to mods by default.** A mod needs explicit permission, and even then gets memory-only storage for that session.

"Clear browsing data" needs care: the person expects it to clear history held by a mod. The core should show which mods confirmed and which did not.

---

## 5. Commands, events and decisions

### 5.1 Three separate things

| | Question | Handlers | Can change the outcome? | If slow or broken |
|---|---|---|---|---|
| Event | what happened? | all | no | others continue |
| Decision | what should happen? | in order, first answer wins | yes | skipped, default used |
| Command | please do this | exactly one owner | it is the action | caller gets an error |

One general "middleware" system for all three would be hard to explain and to debug.

### 5.2 Commands

- Declared in the manifest, so they are listed before any code runs. Handled in the service, so they work with no view on screen.
- `await run("bookmarks.add", { url })` returns the result or throws. Keys, palette, menus, CLI and agents use the same path.
- A command about a particular view (focus the search field) declares `"target": "view"` and goes to one copy: the focused one, else the most recently used.
- Each call carries its origin: `person`, `mod:<id>`, `agent`, `cli`. A mod call counts as the person's only when it runs directly inside a click or key handler.
- Copy Herdr's strict arguments: unknown names and wrong-typed ids are errors and never fall back to the current tab (`commands.rs:135-156`).
- Commands that change data may return an undo command. The toast and the undo list are a mod's job.

### 5.3 Decisions

Keep a short, closed list:

`tab.place`, `tab.close`, `window.close`, `link.open`, `address.submit`, `download.place`.

```js
decide("tab.place", (req) => {
  // req: { tab, openerId, openedBy, background, window, modifiers }
  if (req.openedBy !== "external") return pass;
  return { show: true, window: req.window };
});
```

**Creating is separate from placing.** When a page opens a tab, the core creates it and starts loading at once. `tab.place` then decides where and whether to show it. A slow mod delays the placement, not the page, and `window.open` still works. Where it goes *within* a list stays with that list.

Rules:

1. Handlers run in an order the person can see and edit, stored in a settings file. New mods go last. Mods cannot give themselves a priority number.
2. `pass` or an answer; the first answer wins whole. Merging partial answers makes the result hard to predict.
3. Limit of 50 ms each and 150 ms total, then the core default. A late answer is ignored.
4. An error, timeout or invalid answer counts as `pass` and is reported.
5. The core records each decision: who was asked, what they said, how long it took. "Why did this tab open here?" then has an exact answer for people and agents.

**[F]** Herdr's link handlers are a good base: ordered by the layout, `"handled"` or `"pass"`, first handled wins (`herdr-app/src/links.rs:445-462`; `defaults/AGENTS.md:1187-1222`). Differences proposed here: Herdr allows 30 s (`mods.rs:1821`), and an error stops the click.

**[F]** gpui-kit cannot enforce 50 ms today: an event may run for 5 s and the budgets are private constants (`sandbox.rs:751-795`). A per-call limit is a required change. The values 50 and 150 need testing.

**Never decided by mods:** permission prompts, certificate errors, the URL shown as the page's true origin, and recovery.

### 5.4 Events

- Sent after the change is saved or applied, in one order for all mods. Handlers run later, not inside the change.
- **Facts** (navigation, close, download finished) are queued. **Current state** (title, progress, audio) keeps only the latest value.
- Each mod's queue is bounded at 1,000. On overflow, drop state updates and send one `resync`, meaning "read everything again". Herdr's folder watcher does this with a root path (`herdr-app/src/files.rs:330-345`).
- Render must not cause changes. Reject commands and writes made during render.

---

## 6. When things go wrong

| Failure | Protection |
|---|---|
| A mod corrupts its own data | per-mod file, backups before migrations and updates, restore one mod without touching others |
| A mod corrupts another's data | no shared writable store, no direct database access, database folder outside file permissions |
| A mod closes every tab | close is always reversible: record, back/forward state and attached data go to the closed list, with one undo for the whole batch |
| ...repeatedly, or many at once | more than 10 closes by one mod without a person's click pauses that mod and asks. The core shows this, not a mod |
| A tab is open but in no list | helper places unlisted tabs; the core's screen lists all open tabs; sound and camera state always reachable |
| Slow event handler | stopped at its limit, reported by mod name; three in a row pauses that handler |
| Slow decision | default used |
| Endless event loop | each event carries its chain of causes. Stop at depth 16, or when the same handler appears 3 times. A per-mod rate limit catches loops that go through timers |
| Endless state loop | equal values do nothing; changes during render are errors |
| Mod crashes on load | last good version keeps running, as Herdr does (`defaults/AGENTS.md:1157`). Keep that version *on disk* too, so it survives a restart |
| Bad migration | rolled back; old code and old data stay together |
| Data and code out of step after undoing an edit | a saved version is a pair: mod source plus the database backup from that moment |
| Memory growth | no heap limit exists today (`sandbox.rs:671-678`), and all mods share one heap. Set a generous total limit and report use by mod if possible |
| Process crash from script or engine | `core.db` already has the tabs; three crashes within a minute start recovery mode |

**Undo has three levels.** Keep them distinct in the interface:

1. *Action*: reopen tabs, restore a bookmark. Immediate.
2. *Edit*: an agent changed a mod; go back to the previous source.
3. *Data*: restore one mod's database to yesterday.

**Recovery mode** is drawn by Rust with no JavaScript. It opens after repeated crashes, with a key held at launch, or from the macOS menu bar, which mods cannot change. It shows the tabs, an address field, each mod with its on/off switch and last error, "go back to last good version", "restore data", and "ask the agent with this error". Herdr's `app.reset` is the precedent, but covers only layout and keys (`window.rs:4691-4712`).

**The core must be usable alone.** With no mods it shows one page, an address field and a plain tab list. That is also what recovery uses.

---

## 7. What the core ends up owning

- tab facts, page content, closed tabs, attached tab data
- windows and which tab is in which slot
- storage, backups, secrets, icon cache
- mod lifecycle, interfaces, dispatch, limits
- commands registry, events, the decision list and their records
- permissions, true origin display, recovery

Not in the core: order, pins, folders, spaces, history, bookmarks, next/previous tab, address suggestions, the palette, menus, toasts, undo interface.

## 8. Build order

1. `core.db` with tabs, closed tabs, slots. Plain Rust recovery screen.
2. Commands with results; tracked `useTab`/`useTabs`.
3. Headless services. This is the riskiest item, so prove it early.
4. Per-mod kv, then collections.
5. `tabs` mod and `organizer@1` with two views (vertical and horizontal) sharing one order. This tests the order design.
6. `bookmarks@1` with **two** providers, and swap them with data. This tests the interface design.
7. `history` mod, killed and reloaded while browsing. This tests the delivery log.
8. `tab.place`, with a deliberately slow mod.

## 9. Unknowns

1. **Headless services and provider-policy dispatch in gpui-kit.** Neither exists. Needs a spike: run A's handler under A's policy when B asks, with results returning to B.
2. **One JavaScript context for all mods.** Is separation good enough, and what is the cost of one context per mod? Section 4 works either way because only plain data crosses.
3. **Cost of tracked queries** with 500 tabs and frequent title changes. Not measured.
4. **What the web engine can restore** after close or restart: back/forward, scroll, form text. Depends on the engine choice. Until known, undo may need to keep a closed page alive for a few seconds.
5. **How the engine asks about new windows.** Creating first and placing later assumes the core can answer at once.
6. **Whether the 50 ms limit suits real mods**, and whether QuickJS interrupts are frequent enough to enforce it.
7. **Visited-link colouring and clearing engine data** when history belongs to a mod.
8. **Sync between devices.** Out of scope, but random ids, unknown-field preservation and relative moves keep it possible.
9. **How much trust mods get.** Herdr says plainly that mods are trusted code and not sandboxed (`herdr-app/docs/security.md:3-10`). A browser holds sessions and passwords, so the same answer carries more risk here.

## Sources not in the repos

- [Chrome tabs API](https://developer.chrome.com/docs/extensions/reference/api/tabs), [storage](https://developer.chrome.com/docs/extensions/reference/api/storage), [history](https://developer.chrome.com/docs/extensions/reference/api/history), [webNavigation](https://developer.chrome.com/docs/extensions/reference/api/webNavigation)
- [MDN tabs.Tab](https://developer.mozilla.org/en-US/docs/Mozilla/Add-ons/WebExtensions/API/tabs/Tab), [sessions](https://developer.mozilla.org/en-US/docs/Mozilla/Add-ons/WebExtensions/API/sessions), [setTabValue](https://developer.mozilla.org/en-US/docs/Mozilla/Add-ons/WebExtensions/API/sessions/setTabValue)
- Chromium [session_service_commands.cc](https://github.com/chromium/chromium/blob/main/components/sessions/core/session_service_commands.cc), [session_types.h](https://github.com/chromium/chromium/blob/main/components/sessions/core/session_types.h)
- SQLite [pragmas](https://www.sqlite.org/pragma.html), [how to corrupt a database](https://www.sqlite.org/howtocorrupt.html)
- [VS Code extension API](https://code.visualstudio.com/api/references/vscode-api): an extension exports its API by returning it from `activate()`, and users declare `extensionDependencies`. A useful precedent, but it names one extension, not an interface others can implement.
