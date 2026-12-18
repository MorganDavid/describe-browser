# 2. Browser view

The browser view has two halves:

- The **web engine** creates and controls live pages.
- The **[layout](05-ui.md#the-layout)** puts them on screen, in its `pages` area.

Both are in the core. Mods decide what surrounds a page, not how it is placed.

Evidence: [research/browser-view.md](research/browser-view.md).

## What WebKit gives us

One `WKWebView` is **one page with its own back/forward history**. WebKit has no tab list, no session file and no window management.

| WebKit provides | We build |
|---|---|
| Loading, drawing, scrolling, JavaScript | Tabs, order, switching |
| Back and forward within a page | A history database, as a mod |
| Separate cookie stores | Profiles you can choose |
| A saved-state blob for one page | Session restore |
| A callback when a site asks for the camera | The prompt, and remembering the answer |

## Layering: menus over pages

GPUI's `NativeView` puts the page **behind** the interface and leaves a hole where it should show.

```mermaid
flowchart TB
    menu["Front: menus, popovers, dialogs (GPUI)"]
    ui["Sidebar and toolbar (GPUI), with a hole for the page"]
    host["PageHostView: a plain native view we own"]
    page["Back: WKWebView"]
    menu --- ui --- host --- page
```

Menus are then ordinary GPUI drawing. GPUI's own example shows a command palette over a live `WKWebView`.

**Why add `PageHostView`?** Video fullscreen and the docked inspector move or resize the page themselves, while GPUI expects to control the view it was given. The extra view is intended to let both do their job. Passing focus through it and fullscreen are still unproven, so Prototype A tests them.

### Limits

| Limit | What we do |
|---|---|
| A strip may show at the edge for a frame or two while a page resizes | Give the window the theme's background, so the strip isn't black. Don't animate page size. Slide panels over the page, then resize once. |
| The hole has square corners | Draw a ring in the surrounding colour; patch GPUI later if needed |
| GPUI can't blur a page | Use a snapshot for frosted effects |
| VoiceOver can't currently reach pages | Needs a fix in GPUI. **Must be solved before a public release.** |
| Menus can't extend past the window edge | Use a child window later, only where needed |

`NativeView` is about three weeks old. Use `gpui-pre` 0.3.16 or later, because in 0.3.14 even hover-only elements above a page block its clicks. By release date, 0.3.16 should include the fix; the first prototype has to confirm it.

## Where pages appear

The core draws each [pane](03-tabs.md#panes) like this:

| The pane's tab | What the core draws |
|---|---|
| A web page | The live page |
| A mod | That mod's view |
| None, or the page crashed | A plain message |

Mods add the rest: the address bar, and a [`pane-header`](05-ui.md#panes-and-splits) with a title and buttons when there is more than one pane. Either can show `tab.live` as a loading bar. It must be drawn over the page or inside the mod's own space, because adding a row would resize the page on every load.

### The `Page` element

**After the MVP.** A mod that [places everything itself](05-ui.md#mods-inside-mods) can place a page too:

```js
import { Page } from "core/ui";

Page.new(tab.id).size_full()
```

`Page` takes a tab ID. A mod never receives the native view. One page can appear in **one place at a time**; a second place for the same tab shows a message instead.

## Page lifecycle

Changed on 18 December 2026 by [plan 32](32-unloading-idle-tabs-plan.md), which is built.

```mermaid
stateDiagram-v2
    [*] --> NotLoaded: restored from disk
    [*] --> Visible: opened in front
    [*] --> Hidden: opened in background
    NotLoaded --> Visible: shown
    Visible --> Hidden: another tab shown
    Hidden --> Visible: shown
    Hidden --> Unloaded: not shown for a while, too many loaded, or memory short
    Unloaded --> Visible: shown, where it was
    Visible --> Crashed: page process ends
    Hidden --> Crashed: page process ends
    Crashed --> Visible: reload
```

- **Unloaded:** the page is dropped. Only its saved state (`interactionState`) and zoom stay, in memory.
- The core unloads by itself: after `unloadTabsNotShownForMinutes` (60), when more than `maximumLoadedTabs` (25) are loaded, and sooner when macOS says memory is short. Both are in `settings.json`. The rules are in `src/deciding_which_tabs_to_unload.rs`.
- It skips tabs that are shown, loading, playing a `<video>` or `<audio>`, or using the camera or microphone. Text typed into a page and not sent may be lost.
- Mods can't unload a tab or keep one loaded. There is no "Parked" state: WebKit already slows pages that aren't in the window.

How this maps to `tab.live`, which mods see:

| Page state | `tab.live` |
|---|---|
| Visible or Hidden | `loading` or `ready` |
| Unloaded after being open | `unloaded` |
| Never loaded since the restart | `none` |
| Crashed | `crashed` (not built) |

After a restart, tabs begin not loaded and only the shown one loads. A tab that was unloaded is `none` then, because its saved state is only in memory.

## When a site opens a new window

WebKit needs the new page **immediately**, so it can't wait for a mod.

```mermaid
sequenceDiagram
    participant Site
    participant WebKit
    participant Core
    participant Mod as Deciding mod

    Site->>WebKit: window.open(...)
    WebKit->>Core: Give me a page now
    Core->>Core: Check your popup setting, then create page and tab
    Core-->>WebKit: New page
    WebKit->>Site: Starts loading
    Core->>Mod: tab.place: where should this go?
    alt Answer within the time limit
        Mod-->>Core: Show it in this pane
    else No answer
        Core->>Core: Use the default
    end
```

Popups that don't follow a click are blocked by default. This is a core setting per site, because the answer can't wait for a mod. Mods can read and change the setting, and they receive an event when something is blocked.

## Engine adapter

Three levels: engine, profile, page. Mods and other core systems never see WebKit types.

```rust
trait WebEngine {
    type Profile: WebProfile;
    fn capabilities(&self) -> EngineCapabilities;
    fn open_profile(&self, kind: ProfileKind) -> Result<Self::Profile>;
}

trait WebProfile {
    type Page: WebPage;
    fn create_page(&self, options: PageOptions, events: EventSink) -> Result<Self::Page>;
    fn clear_data(&self, kinds: DataKinds, since: Option<SystemTime>) -> Pending<()>;
}

trait WebPage {
    fn load(&self, target: LoadTarget);
    fn go(&self, delta: i32);
    fn reload(&self, ignore_cache: bool);
    fn save_state(&self) -> Pending<PageStateBlob>;
    fn restore_state(&self, blob: PageStateBlob) -> Result<()>;
    fn set_lifecycle(&self, state: Lifecycle);
    fn surface(&self) -> PageSurface;   // native view now, texture for another engine later
    fn find(&self, query: FindQuery) -> Pending<FindResult>;
    fn snapshot(&self, options: SnapshotOptions) -> Pending<Image>;
    fn run_script(&self, script: ScriptCall) -> Pending<Json>;
    fn close(&self);
}
```

Pages report back through events: state changed, navigation committed, page opened, crashed, download requested, permission requested. Questions carry a one-time reply whose default is **deny** or **cancel**, so a forgotten answer is safe. The longer version is in the research note.

**Chromium later?** The adapter keeps a second engine possible, not easy. Saved state, extensions, page scripts, content blocking and packaging would need separate work.

## Features and gaps

| Works with public API | macOS | Our work |
|---|---|---|
| Profiles | 14.0 | Choosing and managing them |
| Downloads | 11.3 | List, progress, safety checks |
| Camera and microphone prompts | 12.0 | Prompt, remembered answers |
| File upload, JavaScript dialogs, sign-in prompts | 12 or earlier | All of the interface |
| Find in page | 11.0 | No match count is provided |
| Content blocking rules | 10.13 | Choosing and updating lists |
| Extensions | 15.4 | Tabs, windows, prompts, installing |
| Location prompts | 27.0 | No public option on older versions |

| Gap | Plan |
|---|---|
| Mute, and knowing a tab is playing sound | Private WebKit API, isolated and optional |
| Website notifications | Private API, or leave out at first |
| Favicons | Read the page's icon link and fetch it ourselves |
| Picture in picture | Investigate |
| Opening the inspector from our interface | Use Safari's Develop menu at first |
| Passkeys on any site | Needs Apple's approval; see [plan 29](29-passkeys-plan.md) |
| iCloud Keychain passwords | macOS's own panel opens on a login field, without approval; see [plan 27](27-passwords-without-apples-approval-plan.md). Suggestions and saving need more; see [plan 28](28-passwords-with-apples-browser-list-plan.md) |
| Protected video | Unknown until tested in a signed app |

**Passkeys** need an entitlement requested by the Account Holder of an *organization's* Apple developer account, and developers report long waits. Personal accounts may work too, see [plan 29](29-passkeys-plan.md#company-or-personal-account). If this is to be a daily browser, apply early.

Private API rules out the Mac App Store, so plan to distribute the app directly.

## Security rules

1. View and data mods never run inside pages. [Site mods](13-site-mods-plan.md) do, only on the sites they name.
2. Each site mod's scripts get their own isolated world, unless its manifest asks for the page's own. A mod for every site must also say so in its `mod.json`.
3. Page messages are checked in Rust for origin, frame and shape.
4. The core draws permission prompts and the true page address where mods cannot cover them.
5. Websites cannot open internal pages.

## Requirements

| ID | Requirement | Level |
|---|---|---|
| WEB-1 | Show a live page wherever the layout puts it | Must |
| WEB-2 | Menus and dialogs draw above pages and take clicks and typing correctly | Must |
| WEB-3 | Show two or more pages side by side | Must |
| WEB-4 | App shortcuts work while a page has focus | Must |
| WEB-5 | Sites can open tabs without waiting for a mod | Must |
| WEB-6 | Moving a page between panes doesn't reload it | Must |
| WEB-7 | File upload, dialogs, sign-in prompts and downloads work | Must |
| WEB-8 | Every page question has a safe default and a time limit | Must |
| WEB-9 | Fullscreen video works | Must |
| WEB-10 | Idle pages can be parked or unloaded and come back | Should |
| WEB-11 | Find, zoom, print, page snapshots | Should |
| WEB-12 | Content blocking, with [site mods](13-site-mods-plan.md#step-3-ad-blocking-m) | Must |
| WEB-13 | VoiceOver can read pages | Must before public release |
| WEB-14 | Multiple profiles and private tabs | Should |
| WEB-15 | [Site mods](13-site-mods-plan.md), which are web extensions, need macOS 15.4 | Must |
| WEB-16 | Passkeys | Later |
