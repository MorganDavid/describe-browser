# 32. Unloading idle tabs: plan

Written on 18 December 2026. Nothing is built yet.

**The goal: a tab that you haven't looked at for a while gives back its memory, and when you show it again, it comes back where you were.** The core does it by itself, with one setting. Mods can see which tabs are unloaded, and can unload a tab or keep one loaded.

Today nothing is unloaded. Every page that has been shown since the start keeps its `WKWebView`, and its web process, until the tab closes. With 50 tabs that is several GB.

In this document, **tested** means on this Mac (macOS 27.3) on 18 December 2026, **read** means in documentation, headers or someone's report, and **inferred** is my own reasoning.

## How others do it

- **Chrome (Memory Saver)** unloads ("deactivates") tabs that you haven't used for a while. The modes Moderate, Balanced and Maximum only change how long "a while" is, and Google doesn't say how long. It also unloads on memory pressure. It skips tabs that play audio or video, share the screen, show notifications, download, have a half filled form, are pinned, or use USB or Bluetooth. You can list sites to keep active. An unloaded tab's icon gets a ring, and it reloads when you show it. Extensions see `tab.discarded`, call `chrome.tabs.discard()`, and set `autoDiscardable: false`. (Read: [Chrome's help](https://support.google.com/chrome/answer/12929150), the extensions API.)
- **Chrome inside** has much more: a score for each tab, freezing before unloading, and "recently audible" timers. We don't need any of it.
- **Edge (Sleeping tabs)**: a timer from 5 minutes to 12 hours, 2 hours by default, and sleeping tabs are dimmed. (Read, not checked again.)
- **Firefox** unloads only when memory is low, least recently used first, and skips audio, pinned tabs and video calls. (Read.)
- **Orion** suspends tabs in its Low Power Mode, or when you ask, and marks them with a moon. Users ask for a timer. (Read: [Kagi's blog](https://blog.kagi.com/orion-features), [Orion feedback](https://orionfeedback.org/d/3592-auto-suspend-tabs).)
- **Safari** has no setting. WebKit ends a web process that uses far too much memory, and Safari reloads the page with a note. (Read in reports.)
- **Arc** archives (closes) old tabs after 12 hours to 30 days. That is closing, not unloading.

**What we take:** a timer, sooner when memory is short, a few protections, a mark that mods can draw, and an API like Chrome's `discard` and `autoDiscardable`. **What we leave out:** scores, freezing, a site list (a mod can keep tabs loaded by site), pinned tabs (the core has none).

## What WebKit gives us

| Question | Answer |
|---|---|
| Can the state of a page be saved and put in a new `WKWebView`? | **Yes**, with `interactionState`, public since macOS 12. **Tested:** it is `NSData`, 137 bytes for a small page. A new view with it loads the same address, at the same scroll position, with the same back/forward list |
| Does it keep what you typed in a form? | **Tested: not text that a script put in a field.** Apple's header says "form data". Real typing is not tested yet: step 0 |
| What is lost anyway? | Everything that only lived in the page: scripts' state, where a video was, a chat that isn't saved, a page that came from a form (it may load again or ask to send again). Inferred |
| Does the zoom come back? | **No**, it belongs to the view. The browser must keep it and set it again. Inferred from `src/browser.rs`: zoom is only stored in the page |
| Does a page say that it plays sound? | **Private:** `_isPlayingAudio`, which Safari uses for its speaker icon. **Tested:** it exists. Read in WebKit's source: it can be observed. Public, but only when asked: `requestMediaPlaybackState`, which knows about `<video>` and `<audio>`, not Web Audio |
| Camera and microphone? | **Public** and observable: `cameraCaptureState`, `microphoneCaptureState`. Screen sharing only private: `_displayCaptureState`. **Tested:** all three exist |
| Does a download go on when its tab's page goes? | **Yes.** Tested for closed tabs in [the downloads plan](20-downloads-plan.md#what-was-found-out) |
| Can we hear that memory is short? | **Yes**, `DISPATCH_SOURCE_TYPE_MEMORYPRESSURE`, with the levels normal, warn and critical. Read in `dispatch/source.h` |
| Do hidden pages already use less? | WebKit slows the timers of a view that isn't in a window. It still holds all its memory. Inferred and read |

Private names are checked with `respondsToSelector:` first, as for passwords. **If the browser can't tell whether a page plays sound, it doesn't unload it by itself.**

## The rules

Every minute, and at once when macOS says memory is short, the browser looks at each tab. It unloads a tab when all of these are true:

1. It has a live web page. Tabs with a mod, and tabs that are unloaded or not loaded yet, are skipped.
2. It isn't shown, and isn't the tab that is just closing.
3. It hasn't been shown for long enough. "Since" is `lastViewedAt`, or `openedAt` if it never was shown. How long:
   - normally, the setting `unloadTabsNotShownForMinutes`, 60 by default.
   - when memory is short (warn): 10 minutes.
   - when memory is very short (critical): 0, so every tab that isn't shown.
4. It isn't loading.
5. It doesn't play sound, and hasn't for the last minute. A song between two tracks is still playing.
6. It doesn't use the camera, microphone or screen.
7. You haven't typed in it since it loaded. See step 4.
8. No mod keeps it loaded.

That is all, apart from the limit below. No scores.

### The limit on loaded tabs

The timer doesn't help if you open 50 tabs in ten minutes, and memory pressure only starts when the Mac is already slow. So there is also a limit on how many tabs have a live page at once: **25 by default**, the setting `maximumLoadedTabs`.

- It is checked whenever a page is made (a tab is shown, opened, or a page opens one), and not only every minute.
- While more than 25 tabs have a page, the one shown longest ago is unloaded first (`lastViewedAt`, or `openedAt` if it never was shown), until there are 25 again.
- Rules 1, 2 and 4 to 8 still apply; only rule 3, the time, doesn't. So a tab that is shown, plays sound, uses the camera or is kept loaded is never unloaded for the limit. If too many tabs are protected, there are more than 25. It never breaks a call to stay under it.
- It counts tabs, not memory: one heavy page can use as much as 20 light ones. It is a rough guard, and the timer and memory pressure do the rest.
- `null` turns it off.

**This changes [the browser view](02-browser-view.md#page-lifecycle).** It said that the core unloads only when memory is short, and that a timer belongs in a mod. The reasons to change it: pages in the background still use the battery and the processor, data mods have no timer, and a setting is simpler than a mod. Decided on 18 December 2026. A mod can still turn the timer off and do its own. The "Parked" state there is not built: WebKit already slows hidden pages.

## What happens

**Unloading a tab:**

1. The browser asks the page for its saved state (`interactionState`) and its zoom.
2. It keeps both in memory, next to the tab, and drops the page. Its web process ends.
3. The tab's `live` becomes `unloaded`. Its title, address, icon and `canGoBack` stay as they were.
4. Mods hear `tab.onUnload`.

**Showing it again:** the browser makes a page from the saved state, the same way as a tab from before a restart (`load_restored_page`, so the saved title stays until the page has one). It sets the zoom. `live` becomes `loading`, then `ready`, and `page.onLoad` comes as for any load. If the saved state doesn't work, it loads the address.

**After a restart:** tabs already start without a page (`live: "none"`), and only the shown one loads. That stays. The saved states are only in memory, so after a restart a tab that was unloaded is `none`, and has no back/forward list, as today. Saving `interactionState` to disk could fix both later, but it holds form text, so it is a decision of its own.

## The tab record

In `src/tabs.rs`, in the tab store:

- `Live::Unloaded`, next to `NotLoadedYet`, `Loading` and `Ready`.
- `is_playing_audio: Option<bool>`: `None` when the engine can't tell.
- `capturing: Vec<Capture>`, with `Camera`, `Microphone`, `Screen`.
- `last_played_sound_at: Option<SystemTime>`: when it last stopped playing sound, for rule 5. The browser sets it when `is_playing_audio` goes from true to false.
- `is_kept_loaded: bool`. Saved, so that a mod's choice lasts. (Open question 2.)

The saved state and zoom are **not** in the tab record. They belong to the browser box, in a map next to `pages`, because only it uses them and they aren't plain data for mods.

## What mods see

In `types/core-tabs.d.ts`, as [the tabs doc](03-tabs.md#the-tab-record) already planned:

```ts
/**
 * "none": not loaded since the browser started. Showing it loads the address afresh.
 * "unloaded": its page was unloaded to save memory. Showing it brings back where you were.
 */
readonly live: "none" | "loading" | "ready" | "unloaded";
/** Missing when the browser can't tell. */
readonly audible?: boolean;
readonly capturing: readonly ("camera" | "microphone" | "screen")[];
/** A mod asked to keep it loaded. */
readonly keptLoaded: boolean;

/** Unloads the page now. Not the tab on screen. Returns whether it did. */
export function unloadTab(tabId: string): boolean;
/** While on, the browser never unloads it by itself. */
export function keepTabLoaded(tabId: string, keepLoaded: boolean): void;
```

`unloadTab` is a request from you, so it skips rules 3 to 7. It refuses only the shown tab and tabs without a page.

In `types/core-data-events.d.ts`:

```ts
/** A tab's page was unloaded. It loads again when the tab is shown. */
"tab.onUnload"?(event: { tabId: string, because: "notShownForAWhile" | "memoryIsShort" | "tooManyLoaded" | Asker }): void | Promise<void>;
```

No event for loading it again: that is `tab.onShow`, then `page.onLoad`.

In `settings.json`, and in `schemas/settings.schema.json`:

```json
"tabs": { "unloadTabsNotShownForMinutes": 60, "maximumLoadedTabs": 25 }
```

`null` turns the timer or the limit off. Memory pressure still unloads. It is in `settings.json` because how much memory a Mac has is personal, not part of a config.

**Templates:** `vertical-tabs` and the others dim a tab whose `live` is `unloaded`. An "Unload Tab" item in a tab's right-click menu is a choice for you (open question 3).

## The boxes

### A box of its own for the rules

Every rule above is in one new box, **Deciding which tabs to unload** (`src/deciding_which_tabs_to_unload.rs`). It only decides. It has no state, no timer and no WebKit, and it doesn't change anything. Like `decide_what_to_do` in `src/layout/mouse_at_edges.rs`, it gets plain facts and gives an answer:

```rust
pub struct FactsAboutOneTab {
    pub tab: TabId,
    pub has_live_web_page: bool,
    pub is_shown_or_closing: bool,
    pub is_loading: bool,
    /// `None` when the engine can't tell, which protects it.
    pub is_playing_sound: Option<bool>,
    pub last_played_sound_at: Option<SystemTime>,
    pub is_using_camera_microphone_or_screen: bool,
    pub has_text_typed_since_it_loaded: bool,
    pub is_kept_loaded_by_a_mod: bool,
    /// `last_viewed_at`, or `opened_at` if it was never shown.
    pub last_shown_at: SystemTime,
}

pub struct SettingsForUnloadingTabs {
    /// `None` turns the timer off.
    pub minutes_before_unloading_a_tab_not_shown: Option<u32>,
    /// `None` turns the limit off.
    pub maximum_tabs_with_a_loaded_page: Option<usize>,
}

pub enum HowShortMemoryIs { NotShort, Short, VeryShort }

pub enum ReasonForUnloadingTab { NotShownForAWhile, MemoryIsShort, TooManyTabsLoaded }

pub struct TabToUnload { pub tab: TabId, pub because: ReasonForUnloadingTab }

pub fn decide_which_tabs_to_unload(
    tabs: &[FactsAboutOneTab],
    now: SystemTime,
    how_short_memory_is: HowShortMemoryIs,
    settings: &SettingsForUnloadingTabs,
) -> Vec<TabToUnload>;
```

Its answer is ordered, the tab shown longest ago first. Changing a rule, adding a protection or changing the limit only touches this box. A request from a mod, `unloadTab`, doesn't go through it.

### What changes in each box

| Box | Change |
|---|---|
| **Deciding which tabs to unload**, new | All the rules, as above |
| **Tab store** (`src/tabs.rs`) | `Live::Unloaded` and the new facts. Plain data, as before |
| **Browser** (`src/browser.rs`) | Doesn't decide. It owns the timer and the memory level, makes the facts from the tab store, asks the new box, and unloads what it answers. Keeps the saved states. New: `unload_tab`, `keep_tab_loaded`, `unload_tabs_that_should_be_unloaded(now)`, `hear_how_short_memory_is(level)`, `set_settings_for_unloading_tabs`. New `Happened::TabUnloaded { tab, because }` |
| **Web engine** (`src/web.rs`) | `WebPage::save_state() -> SavedPageState` (bytes and zoom). `WebEngine::open_page` takes an optional `&SavedPageState`. `PageState` gets `is_playing_audio` and `capturing`, observed with KVO, so `PageEvent::Changed` comes when they change |
| **Memory pressure**, new (`src/memory_pressure.rs`) | Listens to the dispatch source, and sends `Normal`, `Short` or `VeryShort` on a channel. Knows nothing of tabs. About 40 lines of FFI, or the `dispatch2` crate |
| **Connect boxes** | Sends memory levels and the setting to the browser |
| **Core API** | `live: "unloaded"`, `audible`, `capturing`, `keptLoaded`, `unloadTab`, `keepTabLoaded`, `tab.onUnload` |
| **Tab saver, Storage** | Saves `is_kept_loaded`. `Unloaded` is saved as nothing, like `live` today |

**What crosses:** the saved state goes from the engine to the browser and back, as an opaque value; only the engine can read it. The memory level goes from the new box to the browser. Facts about sound and capture go from the engine to the tab store, through the browser, as the title does. Update [the map](architecture.html) in the same change.

The browser asks the new box every minute, when memory gets shorter, and whenever a page is made (for the limit). The timer is a GPUI task in the browser. Tests of the browser call `unload_tabs_that_should_be_unloaded(now)` with any time, so they never wait.

## Steps

Each works without the next.

### Step 0: find out (S)

With a small Swift app, as for the test above: does `interactionState` keep text that you really typed? Does a page that came from a form send it again? How large is the state of a long page with a long history? Does a YouTube video in a hidden view report `_isPlayingAudio`?

### Step 1: unload a tab, and load it again when shown (M)

`Live::Unloaded`, `save_state`, `open_page` with a state, zoom kept, `unloadTab`, `tab.onUnload`, and the templates dim unloaded tabs. You can unload by hand, from a mod.

### Step 2: sound and capture (S)

`is_playing_audio` and `capturing` in the engine and the tab record, `audible` and `capturing` for mods. A mod can show a speaker icon. Nothing unloads by itself yet.

### Step 3: the timer, memory pressure and the setting (M)

The box that decides, with every rule and the limit on loaded tabs; the Memory pressure box; `keepTabLoaded`; and the settings with their schema. Write the box and its tests first, before the browser uses it.

### Step 4: don't lose what you typed (S, if step 0 says so)

A script of the browser, in its own JavaScript world like `key_in_login_fields.js`, tells the browser when you type in a field (`isTrusted` `input` events) and when the form is sent. The browser keeps a tab with typing loaded. Not needed if step 0 shows that `interactionState` keeps typed text.

## Tests

- **The rules, in the new box:** plain unit tests, with no windows, engine or waiting: facts in, tabs to unload out. One test for each rule: unloaded after the time, not before; not the shown tab; not while loading; not with sound, nor within a minute after; not when the engine can't tell about sound; not with the camera; not when kept loaded; 10 minutes when memory is short, and all but the shown one when very short; with 26 loaded, the one shown longest ago, but not if it is protected, and a protected 26th stays; each setting off with `None`; the order of the answer.
- **The browser, with the fake web engine** (`src/fake_web_engine.rs`): only that it does what the box answers. `FakeWeb` gets `set_playing_audio(tab, on)`, `set_capturing(tab, …)`, and a saved state that is the text `"state of <url>"`, so a test can see that the new page got it. Tests: a tab not shown for 61 minutes is unloaded by the timer; a 26th page unloads one at once; shown again loads with the saved state and the zoom; an unloaded tab after a restart is `none`; `tab.onUnload` with each `because`; the facts it gives the box match the tab store.
- **The checklist:** a step in `hooks-checklist`: "Open example.com in the background, scroll it, then press Unload Tab." Expected: the tab dims, and when shown it is at the same place. A second step: play a video in a background tab, and set the time to one minute; it stays awake.
- **In `tests/site_mods_in_webkit.rs`,** in the page that is already open: scroll, unload, show, and check `scrollY` and `canGoBack`. One check, no new browser.

Also update `src/mod_finder/index_for_agents.md`, `.claude/skills/change-mod-writing/SKILL.md`, `docs/02-browser-view.md` and `docs/03-tabs.md`.

## Not now

- Saving the page state to disk, so the back/forward list survives a restart.
- Showing a small picture of an unloaded page.
- A list of sites that are never unloaded. A data mod can call `keepTabLoaded` on `tab.onOpen` and `page.onNavigate`.
- Tabs with a mod: they have no web page, and their view is cheap.
- More places showing pages. Today one tab is shown at a time. When panes can show several, rule 2 becomes "not shown in any pane".

## Open questions

Decided on 18 December 2026: the timer is in the core, for the battery and the processor; the limit is 25 loaded tabs; the rules are a black box of their own; mods see "unloaded", not "asleep".

1. **60 minutes by default?** Edge uses 2 hours. Chrome doesn't say.
2. **Is `keepTabLoaded` needed now,** and should it last after a restart?
3. **An "Unload Tab" item** in the templates' tab menu, and a shortcut for it?
4. **Should `unloadTab` unload a tab that plays sound,** if a mod asks? This plan says yes, because a mod asks for you.
5. **Private `_isPlayingAudio`, or only the public `requestMediaPlaybackState`?** The public one misses Web Audio, such as some games and music sites.
