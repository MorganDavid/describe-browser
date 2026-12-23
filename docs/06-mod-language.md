# 6. Mod language

Evidence: [research/mod-runtime.md](research/mod-runtime.md).

## Decision

Mods are written in **plain JavaScript using gpui-shell's own style**, the same way Herdr's mods are. There is no compile step, TSX, React or npm.

```js
// mods/vertical-tabs/main.js
import { View, svg } from "gpui-kit";
import { v_flex, h_flex } from "gpui-base";
import { getOpenTabs, showTab } from "core/tabs";
import { useDatamod } from "core/data";

export default class VerticalTabs extends View {
  render(cx) {
    const { list } = this.props;
    const { data } = useDatamod("tab-organizer").items({ list });
    const open = new Map(getOpenTabs().map((t) => [t.id, t]));

    return v_flex().gap(4).children((data ?? []).map((item) =>
      item.type === "folder"
        ? this.folder(item)
        : this.tab(open.get(item.id))).filter(Boolean));
  }

  tab(tab) {
    if (!tab) return null;                      // just closed
    return h_flex().id(tab.id).p(6).gap(6)
      .child(tab.title)
      .when(!viewedToday(tab), (row) => row.child("★"))
      .on_click(() => showTab(tab.id));
  }

  folder(folder) {
    return h_flex().id(folder.id).p(6).gap(6)
      .child(svg("mods/vertical-tabs/folder.svg"))
      .child(folder.name);
  }
}

const viewedToday = (tab) =>
  new Date(tab.lastViewedAt ?? 0).toDateString() === new Date().toDateString();
```

It can look like Rust because gpui-shell copies GPUI's names, such as `v_flex()` and `.on_click()`. It is ordinary JavaScript: the calls record a description, and Rust draws it.

The examples in this plan show the intended shape. Check exact gpui-shell names against its type file.

### Why not TSX?

| | gpui-shell style | TSX with hooks |
|---|---|---|
| Works today | Yes; Herdr ships with it | No |
| Compile step | None | Inside the app |
| What we would build | Nothing | A compiler, a component layer, error mapping |
| Familiar to agents | Less; needs a good guide and examples | More |

TSX would be a convenience, not an ability: it would end up making the same calls. It can be added later without breaking existing mods. Do that only if agents clearly struggle.

Types still help. Mods are `.js`. The app writes one set of `.d.ts` files to `reference/api/` in your setup folder at each start, for editors, agents and `check`. Each of our own modules has a small file. The types of GPUI are one huge file, to search and not to read. gpui-shell would otherwise write a copy into every mod's folder, so we turn that off.

## What we reuse and what we add

```mermaid
flowchart TB
    js["Mod files (.js)"] --> loader["Module loader - reuse"]
    loader --> shell["gpui-shell: views, elements, events - reuse"]
    shell --> gpui["GPUI - reuse"]
    loader --> manager["Mod manager: data mods, reloading, limits - add"]
    manager --> track["Read tracking - add, based on Herdr"]
    manager --> core["core modules: tabs, data, storage, system - add"]
```

We keep a **pinned copy of upstream gpui-kit** with a short list of patches:

1. An adjustable memory limit
2. Restarting the JavaScript engine without closing the app
3. Background tasks that remember which mod owns them
4. Running data mods with no view, and running queries as the right mod
5. Dragging typed items, not only files

We start from upstream rather than Herdr's copy, which has diverged and needs its own patched GPUI. Both are Apache-2.0, so Herdr's ideas and code can be reused with credit.

Upstream warns that this layer is experimental, and it changes almost weekly. Pin it, and update on purpose.

## A mod's files

```text
mods/vertical-tabs/          a view mod
    mod.json
    main.js                  exports a View
    *.js, icons/

mods/bookmarks/              a data mod
    mod.json
    main.js                  exports dataMod({...})
    types.d.ts               optional: describes its queries and actions
```

A view mod's `mod.json`:

```json
{
  "type": "view",
  "version": "1.0.0",
  "core": "1",
  "entry": "main.js",
  "place": "left",
  "size": 240,
  "uses": { "tab-organizer": 1 },
  "commands": { "rename": { "title": "Rename tab" } },
  "permissions": ["tabs.read", "tabs.control"]
}
```

**The folder name is the mod's ID**, so `mod.json` doesn't repeat it. `mods/vertical-tabs/` is always `vertical-tabs`.

A data mod's is in [Storage and data mods](04-storage-and-data-mods.md#writing-a-data-mod). The core reads `mod.json` without running the mod, so it knows every command, dependency and permission in advance.

`place` is a suggestion for where the mod goes when it is first added. After that, [your layout decides](05-ui.md#how-a-mod-says-where-it-goes).

`uses` is information, not a loading order. If `tab-organizer` is missing, the view still loads and gets `status: "missing"`.

## What a mod can import

| Import | Gives | Who |
|---|---|---|
| `gpui-kit`, `gpui-base` | Elements, styles, inputs, animation | View mods |
| `core/ui` | Dragging, overlays; later `Page` and `Mod`, for [placing other mods](05-ui.md#mods-inside-mods) | View mods |
| `core/layout` | Show, hide, resize and move panels in the [layout](05-ui.md#the-layout) | View mods |
| `core/data` | `useDatamod`, `useDatamods`, `datamod` | View mods |
| `core/data` | `saveItem`, `getItem`, `getAllItems`, `deleteItem` | Data mods |
| `core/tabs`, `core/pages`, `core/storage`, `core/system` | The core's abilities, listed below | Both |
| `./file.js` | The mod's own files | Both |

**Why imports, not arguments to `render`?** Helper methods and other files can use them directly, editors know their types, and a misspelled name fails when the mod loads. Each mod still gets its own `core/…` modules, so the core decides what it can do and can supply fakes for `check`.

The core exports plain functions with names that make sense alone, such as `showTab(id)`.

Importing something meant for the other kind of mod is an error with an explanation.

Mods can't import each other's files, and there is no shared helper folder. Every mod works by itself, so it can be shared by itself. Two mods that need the same helper each keep a copy.

Later, the browser may ship its own helpers as `lib/<name>`. Mods could import them but never add to them, so sharing would still work. Add one only when several mods need the same helper.

### Everything the core offers

If a mod can't do something with this list, that is a gap in the core. Phases refer to the [roadmap](08-roadmap.md).

| Area | Abilities | Permission | Phase |
|---|---|---|---|
| `core/tabs` | Read tabs, panes and windows | `tabs.read` | 1 |
| | Open, close, show, navigate, sleep; create and focus panes | `tabs.control` | 1 |
| | See private tabs | `tabs.private` | 3 |
| `core/layout` | Read panels; show, hide, resize and move them | `layout` | 1 |
| `core/pages` | Find, zoom, print | `tabs.control` | 2 |
| | Snapshots | `pages.snapshot` | 2 |
| | Add items to the page's right-click menu | `pages.menu` | 2 |
| | Run scripts and styles in pages, per site | `pages.script` | 3 |
| | Downloads: list, pause, cancel, open | `downloads` | 1 |
| | Per-site settings: popups, zoom, blocking | `sites.settings` | 2 |
| `core/storage` | Key-value, tab data | None; own data only | 1 |
| | Keychain secrets | `secrets` | 3 |
| `core/data` | Databases, queries, actions, events | None | 1 |
| | Decisions | One per decision, such as `decide.tab.place` | 1 |
| `core/system` | Run commands, timers, dates, IDs, theme, idle state | None | 1 |
| | Show a short notice | None | 1 |
| | Copy to clipboard, after a click or shortcut | None | 1 |
| | Read the clipboard | `clipboard.read` | 2 |
| | macOS notifications | `notifications` | 3 |
| | Network requests, per host | `net` | 2 |
| | Read and write chosen folders | `files` | 3 |
| | Run programs | `exec` | 4 |

Timers in a data mod keep running with nothing on screen. Reacting to idle and sleep events is better than polling.

Any mod can call `notify({ text })`. The core keeps the short list of notices, and the `toasts` view mod draws them.

## Local state and inputs

- Keep short-lived state on `this`, and call `cx.notify()` after changing it.
- Create text inputs, nested views and focus handles in `init` or a click handler. gpui-shell refuses to create them in `render()`.
- Rows in a virtual list can have click handlers, but can't create state.

How shared data reaches a view is covered in [Reactivity](09-reactivity.md).

## Loading and reloading

```mermaid
stateDiagram-v2
    [*] --> Discovered: read mod.json
    Discovered --> Loading
    Loading --> Running: view drew, or data mod started
    Loading --> Failed: error, nothing to fall back to
    Running --> Reloading: file saved
    Reloading --> Running: new version works, swap
    Reloading --> RunningOld: new version fails
    RunningOld --> Reloading: file saved again
    Running --> Paused: repeated errors or limits hit
    Paused --> Loading: you turn it on again
    Failed --> Loading: file saved
```

**View mods** load the new version off screen and swap once it has drawn. State on `this` is lost and `kv` is kept, so use `kv` for anything you'd miss, such as an open folder.

**Data mods** can't run two versions at once, because both would change the same data:

```mermaid
flowchart TB
    a["Load the new code"] -->|"fails"| keep["Old version keeps running"]
    a -->|"works"| b["Stop the old version"]
    b --> c["Start the new version"]
    c --> d["Rerun the queries views are using"]
    d --> e["Views draw again with the new results"]
```

The old version gets every request until the new one takes over. Loading changes no saved data, and there is [nothing to migrate](11-data-mods-plan.md#no-migrations), so code that doesn't load does no harm. Code that loads but has a bug can still save wrong data, which is what backups are for.

Reloading a data mod never reloads its views, because they hold only data, not its code. The last good version of every mod is also saved on disk, so a broken edit can't stop the browser from starting.

### Limits and failures

| Problem | Result |
|---|---|
| Mistake in a file | Old version keeps running; the error shows file and line |
| Error while drawing | That mod shows its last good view and an error |
| Error in a query | Views get `status: "error"` and the last good data |
| Endless loop, or no answer | [The mod is started again](11-data-mods-plan.md#a-mod-that-freezes-is-stopped) and reported. The second time, it stays stopped until you save it |
| Too much memory | The JavaScript engine restarts. Tabs, pages and stored data are unaffected; state on `this` is lost. |
| Engine crash | Recovery screen after repeated crashes |

We use gpui-shell's own time limits: 2 seconds to draw and 5 for an event. Changing them needs a patch, so we leave them alone (decided on 13 December 2026).

Starting memory limit, based on Herdr's: 256 MiB for all mods together.

All mods share **one JavaScript engine**, so one mod can slow the others. Since only plain data passes between mods, moving to separate engines later wouldn't change how mods are written.

## Customising a shipped mod

1. The agent runs `browser fork vertical-tabs`, which copies it to your mods folder under the same name.
2. Your copy is used from then on.
3. If we later update the original, the browser tells you. The agent can merge the update because the version you started from is kept.

Your copies are never overwritten.

## Sharing mods

This comes [just after the MVP](10-mvp.md#after-the-mvp). Sharing uses Git; there is no store or registry.

| To share | Do this | Others use it with |
|---|---|---|
| Your whole setup, with its layout | Push `~/.config/describe-browser/` | `describe-browser --config <folder>`, which leaves their own setup alone |
| One mod, in its own repository | Push the mod's folder | `browser add alice/fancy-tabs` |
| One mod from a setup | Nothing more | `browser add alice/my-setup/mods/vertical-tabs` |

`browser add`:

- Copies the files into your mods folder. They are yours to edit, and your setup still works if the original disappears.
- Records the repository and commit, so updates can be merged later. Nothing updates by itself.
- Shows the mod's permissions and asks before adding it.
- Puts it where its `place` suggests, in whatever layout you have. Move it afterwards and your choice wins.
- Refuses to replace a mod you already have. To try another version of `vertical-tabs`, add it under another name and put that name in your layout.

Mods are trusted code, so only add them from people you trust.

## Tools for the agent

| Command | Purpose |
|---|---|
| `browser check [mod]` | Loading, one draw or one run of each query with sample data, types |
| `browser shot [file]` | Picture of the window |
| `browser fork <mod>` | Make an editable copy |
| `browser add <repository>` | Copy in someone else's mod |
| `browser do <command>` | Run any command |
| `browser data <mod>` | List a data mod's queries and actions, and who uses them |
| `browser why <mod>` | What made a view redraw |
| `browser config-problems` | What is wrong now in the layout and each mod, with file and line |
| `browser undo <mod>` | Return to the previous version |

`config-problems`, a first `check` and `shot` came with [stage 6 of the MVP](10-mvp.md#stage-6-live-reload-and-tools-for-the-agent-m). That `check` covers types and the errors in the running browser; the rest follows later. Until there is an installed `browser` command, they are run as `describe-browser config-problems` and so on.

The [mod-writing skill](../.claude/skills/change-mod-writing/SKILL.md), the `AGENTS.md` and `CLAUDE.md` that point to it, and the type files are rewritten at every start to match the installed version. So an agent started in the setup folder needs nothing installed. Because the style is less familiar to agents, **the guide and example mods are part of the product**, not an extra.

Two cautions:

- `check` can't prove a mod is right. It doesn't click everything or wait for later states.
- `shot` can capture private page content. For now pages are always left out. Later, showing them needs an extra option.

Checking types requires TypeScript's checker, which mods don't need in order to run. The MVP runs it with Node. How to bundle it without Node is an open question.

## Permissions

`mod.json` lists what a mod wants. Anything not listed is refused by the API.

This makes mistakes visible and gives you something to review. As explained in [Architecture](01-architecture.md#trust), it is **not protection against a malicious mod**.

## Requirements

| ID | Requirement | Level |
|---|---|---|
| MOD-1 | Mods run as written, with no Node, npm or compile step | Must |
| MOD-2 | Saving a file updates the window within a second | Must |
| MOD-3 | A broken save never replaces a working version | Must |
| MOD-4 | Errors point to the file and line | Must |
| MOD-5 | An endless loop can't freeze the browser permanently | Must |
| MOD-6 | The engine can restart without closing pages | Must |
| MOD-7 | Types and the agent guide always match the installed version | Must |
| MOD-8 | Your edited copies are never overwritten | Must |
| MOD-9 | A mod can be returned to an earlier version | Must |
| MOD-10 | If a data mod's new version doesn't load, the old one keeps running and its data is untouched | Must |
| MOD-11 | Mods can use every ability in the table above, with the stated permission | Must, by its phase |
| MOD-12 | `check` gives a clear pass or fail in under 5 seconds | Should |
| MOD-13 | Updates to a shipped mod can be merged into your copy | Should |
| MOD-14 | TSX | Later, if agents need it |
| MOD-15 | Running mods from people you don't trust safely | Later |
| MOD-16 | A setup or a single mod can be shared through Git | Should, just after the MVP |
| MOD-17 | Every mod works without files from outside its own folder | Must |
| MOD-18 | An added mod that suggests where it goes appears without an agent or hand editing, in any layout | Must for `browser add` |
