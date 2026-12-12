# 8. Roadmap

**Start with the [MVP build plan](10-mvp.md).** It covers prototype A and part of C below in a practical order. This document is the longer view.

## Order

```mermaid
flowchart TB
    p0["Phase 0: three risky prototypes"]
    gate{"Do they work?"}
    p1["Phase 1: smallest real browser"]
    p2["Phase 2: prove customisation"]
    p3["Phase 3: daily use"]
    p4["Phase 4: wider features"]
    rethink["Use the fallback, then update the plan"]

    p0 --> gate
    gate -->|"yes"| p1 --> p2 --> p3 --> p4
    gate -->|"no"| rethink --> p1
```

## Phase 0: three prototypes

These are throwaway. Each one tests something that could change the design, and A and B can be built in parallel.

### A. A menu over a live page

A GPUI window, one `WKWebView` through `NativeView`, and a menu on top.

| Must pass | If it fails |
|---|---|
| Menu draws over the page; clicks and typing go to the right place | Use a child window for menus |
| Focus returns to the same field in the page after closing the menu | Patch GPUI's focus handling |
| Fullscreen video works and returns cleanly | Change the host view, or patch GPUI |
| Opening a sidebar beside the page looks acceptable | Slide over the page, or use a snapshot |
| Typing in Japanese or another composed input works | Must be fixed; no acceptable fallback |

If most of these fail, reconsider a Swift app.

### B. Data mods and reactivity

No browser. One data mod, `bookmarks`, and two view mods that read it with `useDatamod("bookmarks")`. All plain JavaScript. The full checklist is in [Reactivity](09-reactivity.md#what-must-be-proven).

| Must pass | If it fails |
|---|---|
| A data mod runs with no view | Give it a hidden view |
| `bookmarks` uses its own storage whoever calls it | Must be fixed; the data design depends on it |
| Adding a bookmark updates both views. Redrawing everything is fine at first. | Must be fixed |
| Switching to redraw-by-source needs no change to the mods | Must be fixed before writing more mods |
| Reloading `bookmarks` keeps old data on screen | Reload its views too |
| A broken save changes nothing | Must be fixed |
| A migration fails partway and everything returns to the old version | Must be fixed |
| 500 rows with changing titles stay smooth | Split busy parts into nested views |
| An agent writes three small mods correctly from our guide | Improve the guide and examples; then reconsider TSX |

### C. The layout

After A. Dragging rows between mods also needs B. The core places `vertical-tabs`, `horizontal-tabs` and two pages from a [layout file](05-ui.md#the-layout).

| Must pass | If it fails |
|---|---|
| A mod can fail without affecting the others | Must be fixed |
| Two heavy pages resize smoothly while you drag the line between them | Move only the line, and resize once on release |
| Panes can be dragged and swapped without reloading their pages | Must be fixed |
| Saving the layout file moves things without reloading pages | Must be fixed |
| A row drags from one mod to another smoothly, without jumping back on release | Move more of the drag into Rust |
| The sidebar collapses smoothly beside a page and keeps its state | Collapse without animation |
| Any mod can open a menu over the page | Add a special window-level overlay API |

## Phase 1: smallest real browser

- Core tab store, saving and restoring
- Read tracking by source ([stage 2](09-reactivity.md#build-it-in-three-stages)), data mods and their databases
- The layout, changed live from its file and from mods
- `tab-organizer`, `vertical-tabs`, `pane-header`, a basic `address-bar`
- Popups, JavaScript dialogs, file upload, basic downloads, permission prompts
- Panes: create, split, drag, focus and close
- Recovery screen and the other core-drawn prompts
- `undo`, `check` without a running browser, and `shot` in release builds. `errors`, `shot`, `fork` and a first `check` come with [the MVP](10-mvp.md#stage-6-live-reload-and-tools-for-the-agent-m)

**Done when** you can browse for an hour, quit, reopen and find everything where you left it.

## Phase 2: prove customisation

Add `horizontal-tabs`, `bookmarks`, `bookmarks-panel`, `command-palette` and `toasts`. Then give an agent these 20 requests **without changing the core**:

1. Put more space between tabs
2. Star tabs I haven't read today
3. Put Notion links in a folder
4. Put only Google results in tabs along the top
5. Show the sidebar only when I hover at the edge
6. Move the sidebar to the right
7. Show each tab's site name under its title
8. Colour tabs by website
9. Archive tabs I haven't used in 12 hours
10. Show two pages side by side
11. Show bookmarks below my tabs
12. Rename a tab by double-clicking it
13. Preview a page when I hover over its tab
14. Make pinned tabs small squares at the top
15. Warn me when I open a page that's already open
16. Add a shortcut to copy the page address as Markdown
17. Show how long I've spent on each site today
18. Switch between work and personal sets of tabs (same logins; separate logins need profiles)
19. Add a notes panel saved per website
20. Arrange my tabs in a circle

Most need only Phase 1 abilities. These need something more, so it must be ready before the test:

| Request | Needs |
|---|---|
| 5 | Overlays, hover at the window edge |
| 9 | Timers in data mods, and your approval for closing many tabs |
| 13 | Page snapshots, images from memory |
| 15 | The `toasts` mod |
| 16 | Clipboard, shortcuts |
| 17 | Tab-hidden and idle events |
| 19 | Multi-line text input |
| 20 | Nothing more; smoother with rotation and scaling |

**Target:** at least 17 succeed. For each failure, record whether the core lacked a **fact**, an **action** or a **building block**. Add the missing general piece, never the feature itself.

This test decides whether the idea works. Do it before spending time on polish.

## Phase 3: daily use

- `history`, `downloads`, `find-in-page`, `settings`
- Parking and unloading idle pages
- Content blocking
- Profiles and private tabs
- Signed and notarised app, automatic updates
- Solve page accessibility with VoiceOver

Apply for the passkey entitlement at the start of this phase, or sooner.

## Phase 4: wider features

Multiple windows and dragging tabs out, extensions, passkeys, terminal tabs, and letting an agent read a tab you approve.

**Terminal:** use a separate app for now. The agent needs only the mod files and the `browser` command, so nothing is blocked. Tabs already allow a new content type later.

**Agent access to tabs:** this needs its own design because page text can try to manipulate an agent that also has a shell. Nothing in Phases 1–3 should expose page content to the agent by default. `browser do` must not become a way around that.

## When each building block is built

Numbers are from [Interface](05-ui.md#what-exists-and-what-we-add).

| Phase | Building blocks |
|---|---|
| **0** (prototype quality) | 3 drag and drop, 11 the layout |
| **1** | 3, 11 and 5 overlays properly; 6 focus and scroll; 7 shortcuts |
| **2** | 1 `Mod`, 2 `Page`; 4 layout animation; 8 images from memory |
| **3** | 10 scale, rotate and colour animation |
| **4** | 9 multiple windows |

## Biggest risks

| Risk | Why it matters | Response |
|---|---|---|
| **Data mods don't fit gpui-shell** | It has no mods without views, and runs code as the caller | Prototype B; needs a patch |
| **Agents write the less familiar style badly** | Customising by agent is the whole point | Good guide and examples; TSX later if needed |
| **Resizing live pages may look rough** | Panes and sidebars are resized often | [Test it](10-mvp.md#part-1-the-two-page-test-s) before building the layout; resize on release if needed |
| **`NativeView` is three weeks old** | All layering depends on it | Prototype A; pin the version |
| **gpui-kit changes quickly** | Updates may break us | Pinned copy, few patches, offer them upstream |
| **One slow mod affects all** | The interface could stutter | Limits; drag and scroll in Rust; pause bad mods |
| **Mods aren't isolated** | A browser holds your logins | Only your own mods and those from people you trust; `add` asks first; no mod store |
| **Passkeys and Keychain** | Some people can't switch without them | Test early; apply early |
| **Pages hidden from VoiceOver** | The browser would exclude people | Fix before public release |
| **Scope** | A browser is huge | Don't start Phase 3 until Phase 2 passes |

## Decisions still open

| Question | Suggestion | Decide by |
|---|---|---|
| Product name and bundle ID | Choose before real use; changing it later loses logins | Phase 1 |
| Are private WebKit features acceptable? | Yes, behind one switch, outside the App Store | Phase 1 |
| Does closing a window close its tabs? | Yes, with undo | Phase 2 |
| How is TypeScript's checker provided to agents? | Bundle it with the developer tools | Phase 1 |
| Should dragging a tab beat automatic placement forever, or until it closes? | Until it closes | Phase 2 |
| Organisation Apple account for passkeys? | Only if this will be released | Phase 3 |
| Open source, and under what licence? | Apache-2.0 would match the main dependencies | Before sharing |

## Before the first prototype

On this Mac, the Rust toolchain was not found on the command path, so it must be installed first. Full Xcode is not needed for local builds: GPUI can compile its shaders at run time, and Apple's command line tools are already installed.
