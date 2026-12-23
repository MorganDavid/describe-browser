# 32. Unloading idle tabs: plan

Written on 18 December 2026, and built the same day on the branch `unloading-idle-tabs`. Where the build differs from the plan:

- Whether a page uses the camera or microphone isn't in the tab store. The browser reads it from the page when it collects the facts, because only it uses it.
- The browser checks the limit right after a tab got a page, not inside `put_in_window`, because the new tab must be in the store to be counted.
- It first asks the box as if no page played anything. Only if a tab could go are the pages asked, so hidden pages aren't woken every minute.
- `settings.json` is read by `read_settings_for_unloading_tabs()`, in the box that decides, and live reload gives the result to the browser.
- The test config keeps at most **3** tabs loaded, not 2, so that the other steps of the checklist are less disturbed. Tests of the checklist that count pages turn unloading off.
- `requestMediaPlaybackState` is checked with real WebKit in `tests/site_mods_in_webkit.rs`: a hidden tab that plays a nearly silent tone stays loaded, and the tab after it goes instead. A YouTube video is only checked by hand, with the checklist step "Keep a playing video loaded".

**The goal: a tab that you haven't looked at for a while gives back its memory, and when you show it again, it comes back where you were.** The core does it by itself, with two settings. Mods can see which tabs are unloaded.

Today nothing is unloaded. Every page that has been shown since the start keeps its `WKWebView`, and its web process, until the tab closes. With 50 tabs that is several GB, and pages in the background still use the battery and the processor.

In this document, **tested** means on this Mac (macOS 27.3) on 18 December 2026, **read** means in documentation, headers or someone's report, and **inferred** is my own reasoning.

## Decided

On 18 December 2026:

- The core unloads by itself: after **60 minutes** not shown, when there are more than **25** loaded tabs, and when memory is short.
- The rules are a **black box of their own**, which only decides.
- Mods see **"unloaded"**, not "asleep". They can't unload a tab or keep one loaded. Those can come later without breaking anything.
- No "Unload Tab" menu item and no shortcut.
- A tab that plays sound is never unloaded. The browser finds out with WebKit's **public** method, not the private one.
- Text that you typed into a page and didn't send **may be lost** when it is unloaded. No protection for it.

## How others do it

- **Chrome (Memory Saver)** unloads ("deactivates") tabs that you haven't used for a while, and also when memory is short. It skips tabs that play audio or video, share the screen, show notifications, download, have a half filled form, are pinned, or use USB or Bluetooth. An unloaded tab reloads when you show it. Chrome sees the sound that each tab makes, because the engine is its own. (Read: [Chrome's help](https://support.google.com/chrome/answer/12929150).)
- **Edge (Sleeping tabs)**: a timer from 5 minutes to 12 hours, 2 hours by default, and those tabs are dimmed. (Read.)
- **Firefox** unloads only when memory is low, least recently used first, and skips audio, pinned tabs and video calls. (Read.)
- **Orion** suspends tabs in its Low Power Mode, or when you ask. (Read: [Kagi's blog](https://blog.kagi.com/orion-features).)
- **Safari** has no setting. WebKit ends a web process that uses far too much memory, and Safari reloads the page with a note. Its speaker icon uses WebKit's private `_isPlayingAudio`. (Read.)
- **Arc** archives (closes) old tabs after 12 hours to 30 days. That is closing, not unloading.

**What we take:** a timer, a limit, sooner when memory is short, a few protections, and a mark that mods can draw. **What we leave out:** scores, freezing, a list of sites, pinned tabs (the core has none), and any way for mods to unload.

## What WebKit gives us

| Question | Answer |
|---|---|
| Can the state of a page be saved and put in a new `WKWebView`? | **Yes**, with `interactionState`, public since macOS 12. **Tested:** it is `NSData`, 137 bytes for a small page. A new view with it loads the same address, at the same scroll position, with the same back/forward list |
| Does it keep what you typed in a form? | **Probably not.** Tested: not text that a script put in a field. Reading `interactionState` doesn't ask the page's process, and WebKit records form text mostly when you leave a page. Accepted: see [Decided](#decided) |
| What is lost anyway? | Everything that only lived in the page: scripts' state, where a video was, a chat that isn't saved, a page that came from a form (it may load again or ask to send again). Inferred |
| Does the zoom come back? | **No**, it belongs to the view. The browser must keep it and set it again. Inferred from `src/browser.rs` |
| Does a page say that it plays sound? | **Public, when asked:** `requestMediaPlaybackState`, which answers `none`, `paused`, `suspended` or `playing` for the page's `<video>` and `<audio>`. It misses sound that scripts make themselves (Web Audio), mostly games. Private, and not used: `_isPlayingAudio` |
| Camera and microphone? | **Public** and observable: `cameraCaptureState`, `microphoneCaptureState`. Sharing the screen can only be seen privately (`_displayCaptureState`), so it isn't a rule. A call that shares the screen usually uses the microphone too. Inferred |
| Does a download go on when its tab's page goes? | **Yes.** Tested for closed tabs in [the downloads plan](20-downloads-plan.md#what-was-found-out) |
| Can we hear that memory is short? | **Yes**, `DISPATCH_SOURCE_TYPE_MEMORYPRESSURE`, with the levels normal, warn and critical. Read in `dispatch/source.h` |
| Do hidden pages already use less? | WebKit slows the timers of a view that isn't in a window. It still holds all its memory. Inferred and read |

A game or a music tool that makes sound with Web Audio, and that you haven't looked at for 60 minutes, can be unloaded. That is accepted.

## The rules

### By time and memory

Every minute, and at once when macOS says memory is short, the browser unloads each tab for which all of these are true:

1. It has a live web page. Tabs with a mod, and tabs that are unloaded or not loaded yet, are skipped.
2. It isn't shown, and isn't the tab that is just closing.
3. It hasn't been shown for long enough. "Since" is `lastViewedAt`, or `openedAt` if it never was shown. How long:
   - normally, the setting `unloadTabsNotShownForMinutes`, 60 by default.
   - when memory is short (warn): 10 minutes.
   - when memory is very short (critical): 0, so every tab that isn't shown.
4. It isn't loading.
5. Its `<video>` or `<audio>` isn't playing. A paused video can be unloaded.
6. It doesn't use the camera or the microphone.

### The limit on loaded tabs

The timer doesn't help if you open 50 tabs in ten minutes, and memory pressure only starts when the Mac is already slow. So no more than **25 tabs** have a live page at once, the setting `maximumLoadedTabs`.

- It is checked whenever a page is made (a tab is shown or opened, or a page opens one), as well as every minute.
- While more than 25 tabs have a page, the one shown longest ago is unloaded first, until there are 25 again.
- Rules 1, 2 and 4 to 6 still apply; only rule 3, the time, doesn't. So a tab that is shown, plays a video or uses the camera is never unloaded for the limit. If too many tabs are protected, there are more than 25. It never breaks a call to stay under it.
- It counts tabs, not memory: one heavy page can use as much as 20 light ones. It is a rough guard, and the timer and memory pressure do the rest.

**This changes [the browser view](02-browser-view.md#page-lifecycle).** It said that the core unloads only when memory is short, and that a timer belongs in a mod. The reasons to change it: pages in the background use the battery and the processor, data mods have no timer, and a setting is simpler than a mod. The "Parked" state there is not built: WebKit already slows hidden pages.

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
- `is_using_camera_or_microphone: bool`, which the page reports when it changes, like its title.

Whether a page plays a video isn't in the record: the browser asks just before deciding. The saved state and zoom aren't either. They belong to the Browser box, in a map next to `pages`, because only it uses them. Nothing new is saved to disk.

## What mods see

In `types/core-tabs.d.ts`:

```ts
/**
 * "none": not loaded since the browser started. Showing it loads the address afresh.
 * "unloaded": its page was unloaded to save memory. Showing it brings back where you were.
 */
readonly live: "none" | "loading" | "ready" | "unloaded";
```

In `types/core-data-events.d.ts`:

```ts
/** A tab's page was unloaded to save memory. It loads again when the tab is shown. */
"tab.onUnload"?(event: { tabId: string, because: "notShownForAWhile" | "memoryIsShort" | "tooManyLoaded" }): void | Promise<void>;
```

No event for loading it again: that is `tab.onShow`, then `page.onLoad`.

In `settings.json`, and in `schemas/settings.schema.json`:

```json
"tabs": { "unloadTabsNotShownForMinutes": 60, "maximumLoadedTabs": 25 }
```

`null` turns the timer or the limit off. Memory pressure still unloads. It is in `settings.json` because how much memory a Mac has is personal, not part of a config.

**Templates:** the tab lists of every template dim a tab whose `live` is `unloaded`.

## The boxes

### A box of its own for the rules

Every rule above is in one new box, **Deciding which tabs to unload** (`src/deciding_which_tabs_to_unload.rs`). It only decides. It has no state, no timer and no WebKit, and it doesn't change anything. Like `decide_what_to_do` in `src/layout/mouse_at_edges.rs`, it gets plain facts and gives an answer:

```rust
pub struct FactsAboutOneTab {
    pub tab: TabId,
    pub has_live_web_page: bool,
    pub is_shown_or_closing: bool,
    pub is_loading: bool,
    pub is_playing_video_or_audio: bool,
    pub is_using_camera_or_microphone: bool,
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

Its answer is ordered, the tab shown longest ago first. Changing a rule, adding a protection or changing the limit only touches this box.

### What changes in each box

| Box | Change |
|---|---|
| **Deciding which tabs to unload**, new | All the rules, as above |
| **Tab store** (`src/tabs.rs`) | `Live::Unloaded` and `is_using_camera_or_microphone`. Plain data, as before |
| **Browser** (`src/browser.rs`, the new code in `src/browser/unloading_tabs.rs`) | Doesn't decide. It owns the timer and the memory level. When it is time, it asks each loaded page that isn't shown whether it plays a video, makes the facts, asks the new box, and unloads what it answers. Keeps the saved states. New: `unload_tabs_that_should_be_unloaded(now)`, `hear_how_short_memory_is(level)`, `set_settings_for_unloading_tabs`, and `Happened::TabUnloaded { tab, because }` |
| **Web engine** (`src/web.rs`) | `WebPage::save_state() -> SavedPageState` (bytes and zoom). `WebEngine::open_page` takes an optional `&SavedPageState`. `WebPage::ask_whether_video_or_audio_plays(answer)`. `PageState` gets `is_using_camera_or_microphone`, observed with KVO, so `PageEvent::Changed` comes when it changes |
| **Memory pressure**, new (`src/memory_pressure.rs`) | Listens to the dispatch source, and sends `NotShort`, `Short` or `VeryShort` on a channel. Knows nothing of tabs. About 40 lines of FFI, or the `dispatch2` crate |
| **Connect boxes** | Sends memory levels and the settings to the browser |
| **Core API** | `live: "unloaded"` and `tab.onUnload` |

**What crosses:** the saved state goes from the engine to the browser and back, as an opaque value; only the engine can read it. The memory level goes from the new box to the browser. Whether the camera or microphone is in use goes from the engine to the tab store, through the browser, as the title does. Whether a video plays is an answer to a question, and isn't kept. Update [the map](architecture.html) in the same change.

The question about video is asynchronous, so the browser waits for every answer before it asks the box, at most one second. A page that doesn't answer counts as playing, so it stays. Tests of the browser call `unload_tabs_that_should_be_unloaded(now)` with any time, so they never wait for the timer.

## Steps

Each works without the next.

### Step 1: the box that decides (S)

`src/deciding_which_tabs_to_unload.rs` with every rule and the limit, and its tests. Nothing uses it yet.

### Step 2: unloading and loading again (M)

`Live::Unloaded`, `save_state`, `open_page` with a state, zoom kept, the question about video, camera and microphone, `tab.onUnload`, the timer, the limit and the settings with their schema. The templates dim unloaded tabs. Check first that `requestMediaPlaybackState` says `playing` for a YouTube video in a view that isn't in the window.

### Step 3: memory pressure (S)

The Memory pressure box, and the browser hearing it.

## Tests

- **The rules, in the new box:** plain unit tests, with no windows, engine or waiting: facts in, tabs to unload out. One test for each rule: unloaded after the time, not before; not the shown tab; not while loading; not with a video playing, but with one paused; not with the camera or microphone; 10 minutes when memory is short, and all but the shown one when very short; with 26 loaded, the one shown longest ago, but not if it is protected, and a protected 26th stays; each setting off with `None`; the order of the answer.
- **The browser, with the fake web engine** (`src/fake_web_engine.rs`): only that it does what the box answers. `FakeWeb` gets `set_playing_video_or_audio(tab, on)`, `set_using_camera_or_microphone(tab, on)`, a page that never answers, and a saved state that is the text `"state of <url>"`, so a test can see that the new page got it. Tests: a tab not shown for 61 minutes is unloaded by the timer; a 26th page unloads one at once; a page that doesn't answer stays; shown again loads with the saved state and the zoom; an unloaded tab after a restart is `none`; `tab.onUnload` with each `because`; the facts it gives the box match the tab store.
- **The checklist:** the test config sets `"maximumLoadedTabs": 2`. A step in `hooks-checklist`: "Open three pages in tabs, scroll the first, and show the third." Expected: the first is dimmed and `tab.onUnload` is in the log. Show it again: it is where you scrolled. A second step: play a video in the first tab, then open two more; it stays loaded.
- **In `tests/site_mods_in_webkit.rs`,** in the browser that is already open, with the limit at 2: scroll a page, open two more, show it again, and check `scrollY` and `canGoBack`. One check, no new browser.

Also update `src/mod_finder/index_for_agents.md`, `.claude/skills/change-mod-writing/SKILL.md`, `docs/02-browser-view.md` and `docs/03-tabs.md`.

## Not now

- Letting mods unload a tab or keep one loaded, such as for an "unload other tabs" button or a list of sites to keep. It can be added without changing anything here: a request from a mod wouldn't go through the box.
- Keeping a tab with typed text loaded, as Chrome does: a script in each page would tell the browser when you type.
- Saving the page state to disk, so the back/forward list survives a restart.
- Showing a small picture of an unloaded page.
- Sound from Web Audio, and sharing the screen. Both can only be seen with private methods.
- Tabs with a mod: they have no web page, and their view is cheap.
- More places showing pages. Today one tab is shown at a time. When panes can show several, rule 2 becomes "not shown in any pane".
