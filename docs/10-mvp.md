# 10. MVP build plan

The MVP answers one question: **can you ask an agent to change the browser, and see it change, without touching Rust?**

It is one mod, a layout file and the smallest core that supports them. Where this document and the [roadmap](08-roadmap.md) differ, follow this one first. It covers prototype A and part of C; basic sharing and data mods (prototype B) come straight after.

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
| **Core (Rust)** | Keeps tabs in memory, runs WebKit pages, loads mods, places mods and the page, redraws everything on any change |
| **`layout.json`** | Says where each mod and the page go |
| **`vertical-tabs` mod** | Address field, tab list, switch, close |

**Not included:** data mods, SQLite, folders, dragging tabs or panes, horizontal tabs, split view, mods inside mods, bookmarks, history, downloads, site permission prompts, recovery screen, terminal. Tabs are listed in the order they were opened.

**Nothing is saved in the MVP.** (Changed since: tabs, logins and the items of data mods [are saved now](11-data-mods-plan.md).) Everything is in memory: tabs, mod state, cookies and logins. Quitting gives you a clean start. The only files the MVP reads are the mods and the layout, and the only ones it writes are types and guides for agents.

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
    s4 --> s5a["5, part 1. Test two pages side by side"]
    s5a --> s5["5, part 2. The layout file"]
    s5 --> s6["6. Live reload, and tools for the agent"]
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
    store -->|"only if something really changed"| pub["publish(tab:id)"]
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

1. **Find mods.** Look in `~/.config/describe-browser/mods/`, then in the shipped mods. `--config <folder>` uses another setup folder. Each mod has a small `mod.json`: `type`, `entry` and `core`.
2. **One identity per mod.** Each mod has its own gpui-shell policy, with files, network and programs off, and its own copy of `core/tabs`. That tells us which mod is calling.
3. **`core/tabs`**, with its types. The functions are the ones marked MVP in [Tabs](03-tabs.md#functions).
4. **Redrawing.** When something changes, refresh every mod, at most once per frame.
5. **The `vertical-tabs` mod**, replacing the Rust tab list. Click a title to switch. Shortcuts and the test menu stay in Rust until stage 7.
6. **Failures.** Show the error in the mod's panel. If your copy of a mod can't load, use the shipped one and say so.
7. **Types.** Turn off gpui-shell's editor files. At each start, write `reference/` and `jsconfig.json` to the setup folder, and a `.gitignore` for them if there isn't one.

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

**Known limits:** an endless loop while drawing freezes the window for up to 2 seconds. gpui-shell fixes that time.

### Stage 5: the layout (M)

**Read first:** [The layout](05-ui.md#the-layout), [Browser view](02-browser-view.md), [UI research](research/ui-primitives.md)

The core owns where everything goes, and reads it from a file. There is no `window` mod.

#### Part 1: the two-page test (S)

A throwaway test, done first because it could change how the layout is built. Put **two heavy live pages** side by side and find out:

- Is dragging the line between them smooth, or does a strip show at the edges? If it looks bad, move only the line and resize the pages once on release.
- Is a drop preview drawn above a page?
- Does a drag keep working while the pointer is over a page?
- Does a page stay loaded when it moves, with its video and typed text intact?
- Can `DockArea`, the docking system in gpui-base, do this while following our own layout? It keeps a layout of its own, and dropping in the middle groups panes as tabs instead of swapping them. If it can't, we write our own.

**Done when** each question has an answer, written down in a new note, `docs/research/two-page-test.md`. Splits themselves come after the MVP.

**Result:** live resizing looks bad, so only the line moves and pages resize once, on release. Since replaced: [everything resizes live](research/live-resize-test.md). We write our own layout instead of using `DockArea`. See [the test](research/two-page-test.md).

#### Part 2: the layout file

Built. See [how it works](stage-5-how-it-works.md).

**Build**
- The Layout box, `src/layout.rs`, grown from the Window box of stage 4. The temporary menu and shortcuts stay until stage 7.
- `row`, `column`, `mod` and `pages`, with `id`, `size`, `min`, `max`, `resizable` and `hidden`. `pages` shows the current tab's page. `props`, `reveal` and the `header` mod come later.
- A shipped `layout.json`, as below, which `run.sh` copies into the app's `Resources`.
- Read `layout.json` from the setup folder, or else the shipped one. The mod finder reads the text, and the Layout box understands it.
- Start one mod for each panel. Any mod named in the file is used, not only `vertical-tabs`.
- Drag the line between panels to resize them, using what part 1 taught us. In the MVP the new size lasts until you quit.

```json
{ "row": [
  { "mod": "vertical-tabs", "size": 240 },
  { "pages": true }
] }
```

**Done when**
- The whole window comes from the layout file.
- Swapping the two entries moves the sidebar to the right.
- A second mod appears after adding its folder and one line to the layout.
- An error in one mod shows an error box in its panel, and the other mods and the page keep working.
- A broken layout file shows an error and the shipped layout is used.
- Dragging the sidebar's edge is smooth beside a heavy page.

### Stage 6: live reload and tools for the agent (M)

**Read first:** [Mod language](06-mod-language.md), [mod runtime research](research/mod-runtime.md), [the first mod's review](research/first-mod-transcript-review.md)

Live reload shows you a change at once. The commands let an agent see it too, so it can fix its own mistakes. As in Herdr, the agent isn't sent errors: its guide tells it to run `check` after every change.

**Result:** all four parts are built. What we learned:

- gpui-shell's time limits are fixed: 2 seconds for drawing, 5 for a click and 10 for loading. An endless loop freezes the window for that long. Shorter limits need a patched gpui-shell.
- If a mod forgets `await` or `catch`, an error in its asynchronous code is lost. gpui-shell doesn't report those.
- The JavaScript engine keeps old versions of a mod's code until you quit. Each is small.

#### Part 1: live reload

**Build**
- Watch the mod folders and reload a mod when its files change.
- Watch `layout.json` and move things when it changes. Mods that only moved keep their state.
- Keep the last working version of a mod or the layout on screen when a new one fails.
- Show the error in the window and print it with file and line.

**Done when**
- Saving a change to a mod or the layout updates the window within a second, and no page reloads.
- Saving broken code changes nothing except to show the error.
- Fixing it clears the error.
- An endless loop in a mod is stopped, and you can still use the browser.

#### Part 2: `config-problems`

`describe-browser config-problems --config <folder>` asks the running browser what is wrong now, and prints it.

**Build**
- A local socket that only you can access, never a network port (ARC-7). Each setup folder has its own, so two browsers don't mix. `shot` uses it too.
- **One list of current errors**, with one owner. The window and the command both read it, so an agent always gets at least what you see.
- The layout's errors, and each mod's errors from loading, drawing and clicks, with file and line. A layout mistake with no line, such as a repeated `id`, names the entry instead.
- An error goes away once it is fixed. Reloading a mod clears its click errors.
- **Wait for the latest save.** If files have changed and the browser hasn't loaded them yet, wait until it has. Otherwise an agent could save, ask at once and be told that all is well.
- Say which version is running, such as "your change failed, so the previous version is still showing".
- Recent `console.log()` messages from mods, kept apart from the errors.
- Exit with 0 if there are no errors and 1 if there are. If the browser isn't running, say so and exit with 2, so that silence never looks like success.

**Done when**
- An agent can break a mod, read the error, fix it and see `config-problems` come back empty, with nobody pasting anything.
- The same works for `layout.json`.
- Saving a broken file and asking at once always reports the error.
- It answers while a mod is stuck in an endless loop, or soon after the loop is stopped.

**In the window,** show every error for now, including errors from clicks, which stage 5 only prints. A setting to hide them comes after the MVP.

#### Part 3: `check`

`describe-browser check --config <folder>` is the one command an agent runs after every change. It checks the types in all your mods, then does what `config-problems` does.

Types catch mistakes in code that hasn't run yet, such as a misspelled function in a click. A trial with TypeScript 5.9.3 took 0.3 seconds. It found a wrong import, event name, tab field, method, argument type and argument count. It missed a misspelled theme colour, because `cx` has no type in plain JavaScript.

**Build**
- Set `noImplicitAny` to `false` in the `jsconfig.json` we write. Without that, the trial gave about 30 complaints about working mods, which would hide the real mistakes. With it, two were left, both about one array argument.
- Run TypeScript's checker with the types in `reference/api/`. For the MVP it needs Node, and `run.sh` copies a fixed version of TypeScript into the app. Mods still run without either.
- If Node is missing, or the browser isn't running, say which half was skipped and exit with 2.
- Tell agents to run it after every change, in the [mod-writing skill](../.claude/skills/change-mod-writing/SKILL.md).

**Done when**
- The shipped mod passes.
- A misspelled function inside a click is reported without clicking.
- An agent with only the skill runs `check` after its change without being asked.

#### Part 4: `shot`, if it stays easy

`describe-browser shot [file.png] --config <folder>` saves a picture of the window and prints its path.

**Try first, for up to a day.** GPUI 0.3.16 can already draw a window to a picture on macOS, with `Window::render_to_image`, but only when its `test-support` option is on. Herdr patched GPUI to avoid that option. Try it without a patch, in development builds only, and find out:
- Does turning on `test-support` change how the real app behaves?
- Does it work when the window is covered or minimised?

**Result:** it works without a patch, also when the window is covered or minimised.

- `test-support` changes two things in the real app: it notes where named elements were drawn, and in debug builds it lets the window's drawing be read back, which costs a little speed. Everything else it adds only runs in tests.
- So every build has it, including releases, where neither of those applies. Check this again when upgrading GPUI.
- The page's area is blank. Tab titles and addresses that mods draw are visible.
- The command writes the file, not the browser. Otherwise an agent in a sandbox could have the browser write anywhere.

If it needs a patched GPUI, stop, write down why, and leave `shot` until after the MVP. Stage 6 is finished without it.

**Pages are left out.** WebKit draws them separately, so their area should be blank. Check that it is, because pages can be private.

**Done when** an agent can move the sidebar, take a picture and see that it moved, without screen-recording permission.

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
- A guide for agents, which is the [mod-writing skill](../.claude/skills/change-mod-writing/SKILL.md). The browser writes it to the setup folder, with a short `AGENTS.md` that points to it: what each mod does, the `core` functions, [when to change the layout and when to change a mod](05-ui.md#which-file-to-change), and how to check a change with `check` and `shot`.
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
- **No features in Rust.** If you are about to write "sidebar", "folder" or "star" in Rust, it belongs in a mod. The layout knows that a mod has a panel, not what the mod is for. Stage 2's temporary menu is the one exception, and stage 7 removes it.
- **Finish each stage's checks before starting the next.**
- **Commit at the end of each stage**, so there is always a working version to return to.
- **Take shortcuts in mods, not in the core API.** Mods are easy to rewrite later; names that mods depend on are not.

## After the MVP

1. **More for agents:** `check` without a running browser, which loads and draws each mod once. Also a setting that hides errors in the window while an older version still works. A mod with nothing to draw always shows a message.
2. **Basic sharing:** `browser add`, which gives a new mod a panel [where it suggests](05-ui.md#how-a-mod-says-where-it-goes), and `--config` to try someone's whole setup. See [Sharing mods](06-mod-language.md#sharing-mods).
3. **Data mods (built):** one data mod with no view, read by a view that is on screen twice (prototype B). Its data can stay in memory at first. See the [build plan](11-data-mods-plan.md), which also covers saving and `tab-organizer`.
4. **Saving (built, except sizes):** switch WebKit to its normal data store, which [saves logins by itself](11-data-mods-plan.md#staying-logged-in). Then SQLite, for data mods and the tab store. Logins never go in SQLite. Resizing with the pointer also saves to `layout.json`.
5. **`tab-organizer` (built, with one list)**, so order and folders are kept, and `props`, so one mod can show different lists.
6. **Redraw by source** (stage 2 of [Reactivity](09-reactivity.md#build-it-in-three-stages)).
7. [Panes and splits](05-ui.md#panes-and-splits), with dragging, building on the stage 5 test.
8. Dragging tabs, then horizontal tabs.
9. [Mods inside mods](05-ui.md#mods-inside-mods), for windows the layout can't describe.

Then continue with the [roadmap](08-roadmap.md).
