# 10. MVP build plan

The MVP answers one question: **can you ask an agent to change the browser, and see it change, without touching Rust?**

It is three mods and the smallest core that supports them. Where this document and the [roadmap](08-roadmap.md) differ, follow this one first. It covers most of prototypes A and C; basic sharing and data mods (prototype B) come straight after.

## Full docs

This plan is the short version. Each stage links to the documents it needs. If they disagree with this plan about the MVP, this plan wins.

- [1. Architecture](01-architecture.md)
- [2. Browser view](02-browser-view.md)
- [3. Tabs](03-tabs.md)
- [4. Storage and data mods](04-storage-and-data-mods.md) (after the MVP)
- [5. UI](05-ui.md)
- [6. Mod language](06-mod-language.md)
- [7. Core mods](07-core-mods.md)
- [8. Roadmap](08-roadmap.md)
- [9. Reactivity](09-reactivity.md)

The research notes hold source-level evidence. They are older, so the numbered documents win over them.

## What it includes

| Part | Does |
|---|---|
| **Core (Rust)** | Keeps tabs in memory, runs WebKit pages, loads mods, redraws everything on any change |
| **`window` mod** | Places the sidebar next to the page |
| **`vertical-tabs` mod** | Address field, tab list, switch, close |
| **`browser-view` mod** | Shows the current tab's page |

**Not included:** data mods, SQLite, folders, dragging, horizontal tabs, split view, bookmarks, history, downloads, site permission prompts, recovery screen, terminal. Tabs are listed in the order they were opened.

**Nothing is saved.** Everything is in memory: tabs, mod state, cookies and logins. Quitting gives you a clean start. The only files the MVP reads are the mods themselves, and the only ones it writes are types and guides for agents.

## The stages

```mermaid
flowchart TB
    s0["0. Set up: an empty GPUI window"] --> s1["1. One live web page"]
    s1 --> s2["2. A menu over the page"]
    s2 --> g{"Menu, clicks and typing all work?"}
    g -->|"no"| fix["Try the fallbacks before going on"]
    fix --> s3
    g -->|"yes"| s3["3. Several tabs, in Rust"]
    s3 --> s4["4. The first mod"]
    s4 --> s5["5. Mods inside mods"]
    s5 --> s6["6. Live reload"]
    s6 --> s7["7. Finish the tabs mod"]
    s7 --> s8["8. The agent test"]
```

The riskiest things come first. Stages 1 to 3 use no JavaScript, so a problem there is clearly about GPUI or WebKit.

Sizes are rough guesses: **S** is a day or two, **M** is several days to two weeks.

### Stage 0: set up (S)

**Read first:** [Architecture](01-architecture.md), [browser view research](research/browser-view.md), [mod runtime research](research/mod-runtime.md)

**Build**
- Install Rust. Full Xcode isn't needed.
- A Rust project in this repository that opens an empty GPUI window.
- Run it as a real `.app` with a fixed bundle ID, because WebKit's storage location will depend on it once we start saving data.
- Pin one GPUI version that has the `NativeView` click fix **and** works with gpui-shell. Add both now, even though gpui-shell isn't used until stage 4.

**Done when** one command builds and opens the window, with GPUI, `NativeView` and gpui-shell all compiling together.

**If it fails:** if no single version suits both, patch gpui-shell to use the newer GPUI. Find this out now, not in stage 4.

### Stage 1: one live web page (M)

**Read first:** [Browser view](02-browser-view.md), [browser view research](research/browser-view.md)

**Build**
- A `WKWebView`, called directly from Rust, shown through `NativeView` in the right-hand part of the window.
- An empty GPUI panel on the left, where the sidebar will go.
- One fixed address.
- WebKit's in-memory data store (`nonPersistentDataStore`), shared by all pages, so no cookies or site data are written to disk.

**Done when**
- The page loads, scrolls, plays video and accepts typing.
- Resizing the window keeps the page in the right place.
- You can sign in to a site and stay signed in until you quit. After reopening, you are signed out.

**If it fails:** run GPUI's own `native_view` example and compare.

### Stage 2: a menu over the page (S–M)

**Read first:** [Browser view](02-browser-view.md), [UI](05-ui.md), [browser view research](research/browser-view.md)

The most important test in the MVP.

**Build**
- A menu drawn by GPUI, written in Rust for now, that opens on a right-click in the left panel and overlaps the page.
- A text field in the menu, just for this test.

**Done when**
- The menu is drawn above the page.
- Clicking the menu doesn't click the page underneath.
- Clicking outside closes it.
- Typing goes to the menu's field, then back to the page's field after the menu closes.
- A shortcut such as Cmd+T reaches us while the page has focus.

**If it fails:** patch GPUI's focus handling, or use a separate small window for menus. If neither works, stop and reconsider Swift.

### Stage 3: several tabs, in Rust (M)

**Read first:** [Tabs](03-tabs.md), [Reactivity](09-reactivity.md), [tabs research](research/tabs-data.md)

**Build**
- The tab store: `id`, `url`, `title`, `live`, `openedAt`, `lastViewedAt`, and which tab is showing.
- Open, close, show, navigate, back, forward and reload.
- One page per tab. Hidden pages stay loaded.
- Links that ask for a new window open a new tab.
- All reads go through `read(key)` and all changes through `publish(key)`. For now, `publish` redraws everything, at most once per frame. See [Reactivity](09-reactivity.md#build-it-in-three-stages).
- Temporary shortcuts to open, close and switch.

**How the tab store works**

The store is a list in Rust, held in memory. It is the only place that knows which tabs exist. Changes come from two directions and take the same path:

```mermaid
flowchart LR
    mod["A mod or shortcut: showTab(12)"] --> store["Tab store: update the tab"]
    webkit["WebKit: the title changed"] --> store
    store -->|"only if something really changed"| pub["publish(tab:12)"]
    pub --> views["Views redraw and read the tabs again"]
```

- This is the same reactivity system that settings and data mods will use later. Tabs are its first user.
- `getOpenTabs()` returns the tabs at once, with no `loading` status, because they are already in memory.
- Live pages are kept separately, matched by tab ID. Mods get plain data, never the page.
- Tabs are in Rust rather than a data mod because WebKit needs an immediate answer when a site opens a new window, and because a broken mod must not lose your tabs.

**Does this need storage first?** No. The MVP saves nothing, so the list in memory is enough. When SQLite comes later, the store will load tabs at startup and save after each change. `getOpenTabs()` and every mod stay the same.

**Done when**
- You can switch between five real sites without any of them reloading, and closing one shows another.
- Setting a title to the value it already has causes no redraw.

### Stage 4: the first mod (M)

**Read first:** [Mod language](06-mod-language.md), [UI](05-ui.md), [Reactivity](09-reactivity.md), [mod runtime research](research/mod-runtime.md)

**Build**, in this order

1. **Find mods.** Look in `~/.config/change-browse/mods/`, then in the shipped mods. `--config <folder>` uses another setup folder. Each mod has a small `mod.json`: `type`, `entry` and `core`.
2. **One identity per mod.** Each mod has its own gpui-shell policy, with files, network and programs off, and its own copy of `core/tabs`. That tells us which mod is calling.
3. **`core/tabs`**, with its types. The functions are the ones marked MVP in [Tabs](03-tabs.md#functions).
4. **Redrawing.** When something changes, refresh every mod, at most once per frame.
5. **The `vertical-tabs` mod**, replacing the Rust tab list. Click a title to switch. Shortcuts and the test menu stay in Rust until stage 7.
6. **Failures.** Show the error in the mod's place. If your copy of a mod can't load, use the shipped one and say so.
7. **Types.** Turn off gpui-shell's editor files. At each start, write `types/` and `jsconfig.json` to the setup folder, and a `.gitignore` for them if there isn't one.

```js
import { View, div } from "gpui-kit";
import { v_flex } from "gpui-base";
import { getOpenTabs, showTab } from "core/tabs";

export default class VerticalTabs extends View {
  render(cx) {
    return v_flex().gap(4).children(getOpenTabs().map((tab) =>
      div().id(tab.id).child(tab.title).on_click(() => showTab(tab.id))));
  }
}
```

**Done when**
- Titles update by themselves as pages load, and clicking a title switches the page.
- 100 changes at once cause one redraw, and setting the same title again causes none.
- Changing a tab while drawing gives an error with file and line.
- A syntax error, a bad import and an error in `render` each leave the page usable, and the error names the mod.
- Your copy of `vertical-tabs` is used instead of the shipped one.
- The tests for tabs, focus and shortcuts still pass.

**Known limits:** an endless loop while drawing freezes the window for up to 2 seconds. Stage 6 shortens that. Saving a mod's file does nothing until stage 6.

### Stage 5: mods inside mods (M)

**Read first:** [Mod language](06-mod-language.md), [Core mods](07-core-mods.md), [UI](05-ui.md), [mod runtime research](research/mod-runtime.md)

**Build**
- `Mod.new(id, props)`, which places another mod.
- `Page.new(tabId)`, which places a live page.
- The `window` and `browser-view` mods. The Rust code now draws only `window`.

```js
export default class Window extends View {
  render(cx) {
    return h_flex().size_full()
      .child(Mod.new("vertical-tabs").w(240))
      .child(Mod.new("browser-view").flex_1());
  }
}
```

**Done when**
- The whole window comes from the three mods.
- Swapping the two lines in `window` moves the sidebar to the right.
- An error in `vertical-tabs` shows an error box there, and the page keeps working.
- A mod that includes itself is refused with an error.

**If it fails:** let Rust place the mods from a simple layout file, as Herdr does. The window would then not be a mod, which is a real loss, so try hard here first.

### Stage 6: live reload (S–M)

**Read first:** [Mod language](06-mod-language.md), [mod runtime research](research/mod-runtime.md)

**Build**
- Watch the mod folders and reload a mod when its files change.
- Keep the last working version on screen when a new one fails.
- Show the error in the window and print it with file and line.

**Done when**
- Saving a change updates the window within a second, and no page reloads.
- Saving broken code changes nothing except to show the error.
- Fixing it clears the error.
- An endless loop in a mod is stopped, and you can still use the browser.

### Stage 7: finish the tabs mod (S–M)

**Read first:** [Core mods](07-core-mods.md), [UI](05-ui.md), [Tabs](03-tabs.md), [UI research](research/ui-primitives.md)

**Build**, as mod code apart from any missing general abilities:
- An address field that opens or navigates, and treats other text as a search.
- A close button on each row, and a highlight on the current tab.
- The right-click menu from stage 2, now drawn by the mod, with "Close tab".
- Shortcuts: new tab, close tab, address field, reload, back and forward.

**Done when** you can browse normally for 30 minutes using only this browser.

### Stage 8: the agent test (S)

**Read first:** [Mod language](06-mod-language.md), [Core mods](07-core-mods.md)

**Build**
- A short `AGENTS.md`: what each mod does, the `core` functions, and how to check a change.
- `browser fork`, and a menu item that opens the setup folder.

**Then ask Claude Code, with no changes to Rust allowed:**

1. Put more space between tabs
2. Add a star to tabs I haven't read today
3. Move the sidebar to the right
4. Show each site's name under the tab title
5. Put Notion tabs under a heading
6. Make the sidebar narrower
7. Make the current tab more obvious
8. Show how many tabs are open

**Done when** at least 7 of 8 work. For any that fail, write down whether a **fact**, an **action** or a **building block** was missing, or the guide was unclear.

## Rules while building

- **No saving.** No SQLite, settings file, `kv` or tab list on disk. If a mod needs to remember something, it keeps it on `this` and loses it on reload.
- **No features in Rust.** If you are about to write "sidebar", "folder" or "star" in Rust, it belongs in a mod. Stage 2's temporary menu is the one exception, and stage 7 removes it.
- **Finish each stage's checks before starting the next.**
- **Commit at the end of each stage**, so there is always a working version to return to.
- **Take shortcuts in mods, not in the core API.** Mods are easy to rewrite later; names that mods depend on are not.

## After the MVP

1. **Basic sharing:** `browser add`, and `--config` to try someone's whole setup. See [Sharing mods](06-mod-language.md#sharing-mods).
2. **Data mods:** one data mod with no view, read by two views (prototype B). Its data can stay in memory at first. This is the largest unproven piece left.
3. **Saving:** switch WebKit to its normal data store so logins last, then SQLite for the tab store, then databases for data mods.
4. **`organizer`**, so order and folders are kept.
5. **Redraw by source** (stage 2 of [Reactivity](09-reactivity.md#build-it-in-three-stages)).
6. Dragging, then horizontal tabs.

Then continue with the [roadmap](08-roadmap.md).
