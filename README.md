# Describe

A macOS browser where almost everything around the web page is a mod. You ask an AI agent for a change, it edits a mod or the layout, and the window updates.

**Status (2026-12-13): stages 0 to 6 of the [MVP](docs/10-mvp.md) are built.** Tabs and live pages work, the tab list is the first JavaScript mod, [`vertical-tabs`](templates/vertical-tabs/mods/vertical-tabs/main.js), and [`layout.json`](templates/vertical-tabs/layout.json) says where each mod and the page go. Saving either updates the window at once, and an agent can ask the browser what is wrong. [Data mods](docs/11-data-mods-plan.md) are built too: mods that own data, and never draw. One of them, [`tab-organizer`](mods/tab-organizer/main.js), remembers the order, folders and pins of your tabs. Your tabs, logins and data are still there when you open the browser again. Finishing the tabs mod comes next, in stage 7. The rest of the plan rests on reading the source of gpui-kit, GPUI and Herdr, plus Apple's SDK headers. It is called Describe: you describe the browser you want, and an agent builds it.

## Try it

```sh
./run.sh                       # your setup folder is ~/.config/describe-browser/
./run.sh --config <folder>     # use another setup folder
```

It blocks ads with [uBlock Origin Lite](https://github.com/uBlockOrigin/uBOL-home), which `run.sh` downloads the first time. After each start, pages can have ads for about 5 seconds. uBlock Origin Lite is made by Raymond Hill, under the GPL version 3.

Everything you change is in a **config**: a folder in `configs/` of your setup folder, which `settings.json` names with `"config"`. The first time you open the browser, it asks which [template](templates) to start with, and copies it to `configs/my-config`. It is yours: the browser never changes it. To make another one, choose **Mods → Create New Config from Template…**. To use another one, choose it in **Mods → Load Config**. The browser restarts with your tabs. If you changed `settings.json` yourself, choose **Mods → Restart Browser**. Saved data, tabs and logins are the same in every config.

To change the tab list, edit `mods/vertical-tabs/main.js` in your config. Save, and the window updates without reloading any page. Some mods, such as `history`, are only a link to the app, which keeps them up to date. The `AGENTS.md` in such a folder says how to replace it with the code. A mod runs only if your config has a folder for it. If what you saved is broken, the last version that worked stays, with the error above it.

To move things, or to add a mod, edit the `layout.json` in your config. This one puts the tabs on the right, above a mod of your own in `mods/notes/`:

```json
{ "row": [
  { "pages": true },
  { "size": 240, "column": [
    { "mod": "vertical-tabs" },
    { "mod": "notes", "size": 120 }
  ] }
] }
```

The buttons and the address field of the tab list are in a [component library](component-library), so an agent can put them in any other mod. What you leave out of `layout.json` is gone, so keep its lines in `floating` and `menu`.

Drag the line between two panels to resize them, unless one of them has `"resizable": false`. The new size lasts until you quit or save the layout. See [the layout file](docs/05-ui.md#the-layout-file) for every setting (`props`, `reveal` and a header for `pages` aren't built yet), and [how it works](docs/stage-5-how-it-works.md) for diagrams.

To try a data mod, open the example with two bookmark panels that share one list. Your own setup isn't touched:

```sh
./run.sh --config examples/bookmarks-test
```

To change the templates, open them from this repository, and choose the one called `edit-…` in **Mods → Load Config** the first time. What you save in [`templates/`](templates) shows at once, and is in the app the next time it is built:

```sh
./run.sh --config edit-templates
```

To try every [hook](docs/12-hooks-plan.md#the-hooks) by hand, open the [test config](test-config). A checklist says what to do and what should happen, and ticks what worked. Below it is a log of every event. `cargo test` does the same steps:

```sh
./open-test-config.sh
```

If your config breaks the browser, choose **Restart in Safe Mode** in the menu **Mods**, or start it with `--safe-mode`. Your files and data stay as they are.

### For agents

With the browser open, run these in another terminal:

```sh
browser=target/debug/Describe.app/Contents/MacOS/describe-browser
$browser check              # run this after every change: types, then errors
$browser config-problems    # errors and warnings now, with file and line
$browser shot [file.png]    # a picture of the window, without web pages
```

Add `--config <folder>` if the browser was started with it. The exit code is 0 if nothing is wrong, 1 if something is, and 2 if part of it couldn't be checked. `check` needs [Node](https://nodejs.org), and `run.sh` downloads TypeScript for it the first time.

Agents learn this from the [mod-writing skill](.claude/skills/change-mod-writing/SKILL.md). The browser writes it to your setup folder as `SKILL.md` at every start, with an `AGENTS.md` that lists everything an agent should or can read, and a `CLAUDE.md` that points to that. So to change your browser, start an agent in that folder: `cd ~/.config/describe-browser && claude`. Your own changes to these three files are lost at the next start, so put your own instructions for agents in `AGENTS.user.md`, which is never overwritten.

The browser also writes everything that an agent looks up to `reference/` in that folder: the types of what mods can import, the component library, the app mods, the templates, [how to find and add changes to websites](.claude/skills/change-site-mod-finding/SKILL.md) that other people made, and a [JSON Schema](schemas) for each JSON file. Those files name their schema on the first line, so an editor such as VS Code explains every setting. `check` doesn't use the schemas, but a test makes sure that the two agree.

To test how well an agent manages, give it a setup of its own:

```sh
./new-config.sh <name>
```

This makes `~/.config/describe-browser-trial-configs/<name>/`, opens a browser with it, and prints where to start the agent. It is outside this repository, so that the agent doesn't read our source or `AGENTS.md`.

## Crash reports and logs

Everything is in `~/Library/Logs/describe-browser/`, which Console also lists:

- `browser.log`: what the browser said lately, with the time. At 5 MB it becomes `browser.1.log`, and three are kept.
- `crash-<time>.txt`: one for each crash, with a backtrace and the versions of the browser and macOS. After a crash, the window says where it is at the next start.

They hold only the website of each address, never the whole address, so you can attach them to an issue. A release build that crashes also gets a report from macOS, in `~/Library/Logs/DiagnosticReports/`. To try it, run `./open-test-config.sh --crash-on-purpose`, which works only in a debug build.

## Tests

While the repository is private, GitHub runs the unit tests only when you press **Run workflow** on [the workflow](.github/workflows/unit-tests.yml), and in every release. They use a fake web engine and GPUI's test windows, so they need no screen:

```sh
cargo test --bin describe-browser
```

**The browser tests only run on your Mac.** [`tests/site_mods_in_webkit.rs`](tests/site_mods_in_webkit.rs) opens the real browser, with real WebKit, so it needs a logged-in Mac with a screen. Run it before you merge a change to pages, site mods or starting the browser:

```sh
pgrep -f site_mods_in_webkit   # only one run at a time: two delete each other's data
cargo test --test site_mods_in_webkit
```

A plain `cargo test` runs both. Also try your change by hand in the [test config](test-config), with `./open-test-config.sh`.

## Releases

1. On `main`, set the new version in `Cargo.toml`, write what changed under `## <version>` in [`CHANGELOG.md`](CHANGELOG.md), and commit.
2. Run `cargo test` locally, for the browser tests that GitHub can't run.
3. `git push origin main:release`.

[The workflow](.github/workflows/release.yml) runs [`release.sh`](release.sh), which stops at once if the version has a tag or no notes. Then it runs the unit tests, builds, signs, notarises, and publishes the `.dmg` on the [releases page](https://github.com/MorganDavid/describe-browser/releases). If it fails, nothing is published. Fix it and push again, or press **Re-run**.

On your Mac, `./release.sh` does the same without publishing, and leaves `target/release/Describe.dmg`. `./release.sh --publish` publishes too. It needs the Developer ID certificate and the notary profile: see [plan 34](docs/34-releases-in-ci-plan.md).

## The idea in one picture

```mermaid
flowchart TB
    person["You"] -->|"ask for a change"| agent["AI agent in any terminal"]
    agent -->|"edits files, runs check and shot"| files["Mod files (JavaScript) and layout.json"]

    subgraph app["The browser"]
        mods["Mods: tabs, address bar, bookmarks, history"]
        api["Core API: facts, actions, storage, UI elements"]
        core["Rust core: tabs, pages, layout, storage, mod runtime, safety"]
        mods --> api --> core
    end

    files -->|"hot reload"| mods
    files -->|"hot reload"| core
    core --> gpui["GPUI draws the interface"]
    core --> webkit["WebKit draws web pages"]
```

## Principles

1. **The core provides abilities, not features.** It can record when a tab was last viewed. It does not know what "unread" means.
2. **Our own mods get no special access.** If the shipped tabs mod needs something private, the API is missing something.
3. **A mod can look broken, but it can't lose your tabs.** Tabs, sessions and stored data live in the core.
4. **The browser is always recoverable.** A plain built-in screen works with every mod turned off.
5. **The agent can check its own work.** It gets types, clear errors, a test command and screenshots.

### When does something belong in the core?

Only if at least one of these is true:

- A mod could not find it out later, such as when a tab was opened.
- A bad mod could cause lasting harm with it, such as by owning the only copy of your tabs.
- It must run on every frame, such as dragging or scrolling.
- It needs a macOS or WebKit API.
- Mods from different people must be able to rely on it, such as where a mod can go.

Otherwise, it is a mod.

## Main decisions

| Topic | Decision | Details |
|---|---|---|
| App and core | Rust | [Architecture](docs/01-architecture.md) |
| Interface drawing | GPUI, with a pinned copy of gpui-kit's JavaScript layer | [Interface](docs/05-ui.md) |
| Window layout | Core-owned. A file says where each mod and page goes; there is no `window` mod | [The layout](docs/05-ui.md#the-layout) |
| Web pages | `WKWebView`, called directly from Rust, behind our own adapter | [Browser view](docs/02-browser-view.md) |
| Menus over pages | GPUI's `NativeView`, which places the page behind the interface | [Browser view](docs/02-browser-view.md) |
| Tabs | Core owns the facts; mods own order, folders and pins | [Tabs](docs/03-tabs.md) |
| Storage | SQLite: one core file, plus one per data mod | [Storage and data mods](docs/04-storage-and-data-mods.md) |
| Sharing data | Data mods, which have no view and never depend on each other. All are used the same way: `useDatamod("bookmarks")` | [Storage and data mods](docs/04-storage-and-data-mods.md) |
| Updating the screen | The core tracks what each view reads and redraws it on change | [Reactivity](docs/09-reactivity.md) |
| Mod language | Plain JavaScript in gpui-shell's style, with no compile step | [Mod language](docs/06-mod-language.md) |
| Terminal | Postponed; use a separate terminal app | [Roadmap](docs/08-roadmap.md) |

## Reading order

1. [Architecture](docs/01-architecture.md): what is core, what is a mod, how they connect
2. [Browser view](docs/02-browser-view.md): pages, layering, popups, the engine adapter
3. [Tabs](docs/03-tabs.md): the tab record, lifecycle, order, restore
4. [Storage and data mods](docs/04-storage-and-data-mods.md): databases, `useDatamod()`, events, commands
5. [Interface](docs/05-ui.md): elements, the layout, panes, dragging, collapsing, animation
6. [Mod language](docs/06-mod-language.md): how mods are written, loaded, checked and reloaded
7. [Core mods](docs/07-core-mods.md): the first mods and how they fit together
8. [Roadmap](docs/08-roadmap.md): prototypes, build order, risks, open questions
9. [Reactivity](docs/09-reactivity.md): how a change anywhere reaches the screen
10. [MVP build plan](docs/10-mvp.md): what to build first, in stages
11. [Data mods build plan](docs/11-data-mods-plan.md): how to build them, IDs and SQLite, in steps

Short on time? Read 1, 9 and 10. For the code as it is built, see the [black box map](docs/architecture.html) and [how the window layout works](docs/stage-5-how-it-works.md).

The evidence, with file and line references, is in [docs/research](docs/research). Where a research note and a numbered document disagree, **the numbered document is the decision**. The research notes are kept as written. In particular, they discuss TSX, hooks, `bookmarks@1` interfaces and the window as a mod, which we have since dropped, they call the `tab-organizer` mod `organizer`, and one wrongly says long-list rows can't have click handlers.

## Words used here

| Word | Meaning |
|---|---|
| **Core** | The Rust program. Mods cannot change it. |
| **Mod** | A folder of JavaScript. It is a view mod, a data mod or a site mod. |
| **View mod** | Draws something. Can read any data mod. |
| **Data mod** | Owns data and never draws. Can read only the core and itself. |
| **Site mod** | Changes websites, only those it names. It is a web extension, and has no connection to other mods. |
| **Query** | Something you can read from a data mod |
| **Action** | A change you can ask a data mod to make |
| **Page** | One live `WKWebView` |
| **Tab** | The core's lasting record of something you opened. It may or may not have a live page. |
| **Layout** | The core's record of where everything sits, read from `layout.json` |
| **Panel** | A spot in the layout that holds one mod |
| **Pane** | One part of the `pages` area, showing one tab. You can split, drag and close panes |

Requirements are numbered by document, such as `TAB-3`. **Must** means the first usable version needs it ([Phase 1](docs/08-roadmap.md#phase-1-smallest-real-browser), which is after the MVP), **Should** means soon after, and **Later** means the design leaves room for it.

## Licence

Describe is under the [Apache License 2.0](LICENSE). What it comes with has its own licence, in [`licenses/`](licenses): the Inter font (SIL Open Font License), Lucide's icons (ISC), and uBlock Origin Lite (GPL version 3), which is shipped unchanged beside the browser and not built into it.
