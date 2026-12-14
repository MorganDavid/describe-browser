# 1. Architecture

## Layers

```mermaid
flowchart TB
    subgraph modlayer["Mods (JavaScript, replaceable)"]
        direction LR
        vt["vertical-tabs"]
        ab["address-bar"]
        org["tab-organizer"]
        bm["bookmarks"]
    end

    subgraph apilayer["Core API (the only way in)"]
        direction LR
        uiapi["UI elements and layout"]
        tabapi["Tabs"]
        dataapi["Storage and data mods"]
        cmdapi["Commands, events, decisions"]
    end

    subgraph corelayer["Rust core"]
        direction LR
        runtime["Mod runtime and read tracking"]
        tabstore["Tab store"]
        layout["Layout"]
        storage["Storage"]
        bus["Command and event bus"]
        safety["Permissions and recovery"]
        engine["WebEngine adapter"]
    end

    subgraph platform["Platform"]
        direction LR
        gpui["GPUI"]
        quickjs["QuickJS"]
        sqlite["SQLite"]
        webkit["WebKit"]
    end

    modlayer --> apilayer --> corelayer --> platform
```

## Subsystems

| # | Subsystem | Owns | Does not own |
|---|---|---|---|
| 1 | **Web engine adapter** | Pages, profiles, downloads, page permissions | Where pages appear |
| 2 | **Tab store** | Tab facts, closed tabs, panes and what each shows | Order, folders, pins, names, where panes sit |
| 3 | **Storage** | Databases, limits, backups, secrets | What the data means |
| 4 | **Bus** | Delivering commands, events and decisions | What most commands do |
| 5 | **Mod runtime** | Loading, reloading, limits, errors, [redrawing views when data changes](09-reactivity.md) | Mod state that must survive a restart |
| 6 | **UI host** | Elements, dragging items such as tabs, animation, overlays, focus | Appearance |
| 7 | **Safety** | The few screens listed [below](#what-the-core-draws) | Everyday settings screens |
| 8 | **Developer tools** | Command-line tool, `check`, `shot`, generated types | The agent itself |
| 9 | **[Layout](05-ui.md#the-layout)** | Where each mod and pane sits, sizes, splits, and dragging panes and edges | What a mod draws, which panes exist |

The terminal would be a tenth subsystem. It is postponed.

## What is core and what is a mod?

| Thing | Core | Mod |
|---|---|---|
| A tab exists, has an address, was last viewed at 14:02 | ✓ | |
| Tab order, folders, pins, colours, custom names | | ✓ |
| "Unread", "stale", "archive after 12 hours" | | ✓ |
| Loading and drawing a page | ✓ | |
| Where each mod and page sits, its size, splits | ✓ | |
| Where a mod would like to go when first added | | ✓ |
| A pane's title and buttons | | ✓ |
| The drag itself: preview, drop detection, scrolling at edges | ✓ | |
| What can be dragged, and what a drop does | | ✓ |
| Animation frames | ✓ | |
| Whether and what to animate | | ✓ |
| Database files, backups, limits | ✓ | |
| Bookmarks, history, notes | | ✓ |
| Address bar, suggestions, command palette | | ✓ |
| "Allow camera?" prompts and certificate errors | ✓ | |
| Recovery screen | ✓ | |

## What the core draws

Everything else on screen is a mod. Most of these are exceptions because a website could abuse them, or because they must work when mods don't.

| Core interface | Why |
|---|---|
| Site permission prompts | A site must not be able to fake or cover them |
| Website sign-in and certificate prompts | They handle passwords and trust |
| JavaScript `alert`, `confirm` and `prompt` | The page is blocked until answered. A mod may restyle these later. |
| "This mod is closing many tabs" and similar warnings | A mod can't be the judge of itself |
| Recovery screen | Must work with every mod off |
| Error box in place of a failed mod | The mod can't draw it |
| Lines between panels, pane handles and drop previews | They belong to the [layout](05-ui.md#the-layout), and must stay fast |
| A plain message in an empty or crashed pane | No page or mod is there to draw it |

File pickers are the normal macOS ones.

Prompts, warnings and the recovery screen appear in a **protected layer** above all mod overlays. Prompts always show the site's true address, and the macOS menu bar has a "Page Info" item that does too. The everyday address bar is a mod. This protects you from *websites*; a malicious *mod* is a different problem, covered under [Trust](#trust).

## A change from start to finish

You ask for a star on tabs you haven't viewed today.

```mermaid
sequenceDiagram
    actor You
    participant Agent
    participant Files as Mod files
    participant Runtime as Mod runtime
    participant Window

    You->>Agent: "Star tabs I haven't read today"
    Agent->>Files: Copy the shipped vertical-tabs mod and edit it
    Agent->>Runtime: check vertical-tabs
    Runtime-->>Agent: Passed, or an error with file and line
    Files->>Runtime: File changed
    Runtime->>Runtime: Load and draw the new view off screen
    alt New version works
        Runtime->>Window: Swap it in
    else New version fails
        Runtime->>Window: Keep the old version and show the error
    end
    Agent->>Window: shot
    Window-->>Agent: Picture of the result
```

The core needs no change, because `lastViewedAt` is already a fact it records. Data mods follow a stricter order, described in [Mod language](06-mod-language.md#loading-and-reloading).

## Threads

| Where | What runs there |
|---|---|
| Main thread | GPUI, every WebKit call, all mod JavaScript |
| Storage thread | SQLite |
| Background threads | File watching, image decoding, backups |
| WebKit's own processes | Page content, networking, graphics |

Mod JavaScript shares the main thread with the interface because that is how gpui-kit works. So **a slow mod can make the interface stutter**. Time limits reduce this, and dragging, scrolling and animation run in Rust so they don't wait for mods.

## Trust

```mermaid
flowchart LR
    site["Websites: never trusted"] -->|"checked messages only"| core["Core: trusted"]
    core -->|"facts"| mods["Mods: trusted by you"]
    mods -->|"requests"| core
    agent["Agent: runs as you"] -->|"files and command-line tool"| core
    site -.->|"no direct path"| mods
    sitemods["Site mods: trusted by you, only for their sites"] -->|"read and change"| site
    sitemods -.->|"no path"| mods
```

- **Websites** cannot reach mods or run commands. Their JavaScript runs in WebKit's processes; mods run in our engine.
- **Mods are trusted code.** All mods share one JavaScript engine, so permissions catch mistakes and inform you, but **they do not stop a malicious mod**. Installing strangers' mods safely would need separate processes, which is not planned for the first version.
- **[Site mods](13-site-mods-plan.md) can do what you can do on the sites they name**, and send it anywhere. WebKit keeps them away from every other site. They have no connection to other mods or the core.
- **An agent in a terminal runs as you.** The browser's rules can't fully contain it.

## Where things live

```text
change-browse.app/Contents/Resources/
    mods/                                       shipped mods, read-only
    layout.json                                 the shipped layout
    shortcuts.json                              the shipped shortcuts
    defaults.json                               default settings
~/.config/change-browse/
    mods/<id>/                                  your mods and edited copies
    layout.json                                 where each mod goes
    shortcuts.json                              the shortcuts you changed
    settings.json                               your changes: chosen data mods, limits
    AGENTS.md                                   the index: everything that agents should or can read
    CLAUDE.md                                   makes Claude Code read AGENTS.md
    SKILL.md                                    the guide: how to change the browser
    jsconfig.json                               for editors and `check`
    reference/                                  what agents look up: types, schemas, components and shipped files
                                                (these are written again at every start, and ignored by Git)
    AGENTS.user.md                              your own instructions for agents, never overwritten
~/Library/Application Support/<bundle id>/
    core.db                                     tabs, closed tabs, panes and their arrangement, windows, mods already seen
    mods/<install id>/data.db                   settings for every mod; databases for data mods
    other-setups/                               the same, for other `--config` folders
    backups/
    versions/                                   last good copy of each mod
```

Code and data are separate, so editing a mod's folder can't damage its database.

## Requirements

| ID | Requirement | Level |
|---|---|---|
| ARC-1 | Shipped mods use only the public API | Must |
| ARC-2 | With every mod *of yours* disabled, you can open, see, switch and close tabs. The shipped mods are the way back: they take over from a copy of yours that doesn't load or keeps freezing, and **Restart Without Your Mods** in the menu bar uses only those | Must |
| ARC-3 | A mod failing to load, draw or respond never closes a tab or page | Must |
| ARC-4 | Restarting the mod runtime doesn't reload pages | Must |
| ARC-5 | The core has no concept of bookmarks, folders, pins, sidebars or history | Must |
| ARC-6 | WebKit types never appear outside the engine adapter | Must |
| ARC-7 | The command-line tool uses a local socket only you can access, never a network port | Must |
| ARC-8 | Runs from a real `.app` with a fixed bundle ID, even in development | Must |
| ARC-9 | Targets macOS 14 or later | Must |
| ARC-10 | Every mod is a view mod, a data mod or a [site mod](13-site-mods-plan.md). Data only flows from core to data mods to views. Site mods only change websites | Must |
| ARC-11 | Leaves room for separate processes for untrusted mods | Later |
| ARC-12 | The core owns the [layout](05-ui.md#the-layout). It knows which mod goes where, but not what any mod does | Must |

ARC-8 matters because WebKit chooses its default storage folder from the bundle ID. Changing it would appear to sign you out of everything.
