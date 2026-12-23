# 23. Redraw only what changed: plan

Written on 15 December 2026, and steps 1 and 2 were built the same day. Nothing under [If it still stutters](#if-it-still-stutters) was done, and it hasn't been tried with a real trackpad. It replaces stage 2 of [Reactivity](09-reactivity.md#build-it-in-three-stages), and meets RX-2 there.

**The goal: when something changes, only the mods that read it run again, and only their panels are drawn again.** The code of mods doesn't change.

## The problem, before this

Swipe back on a website, and the browser stutters when you let go. WebKit then reports a burst of changes: the address, the title, loading, and whether it can go back or forward. For each one:

1. **Every mod runs its code again.** `src/connect_boxes.rs` calls `redraw_every_mod` for any key.
2. **Every panel is laid out and painted again.** `init` in `src/layout.rs` calls `refresh_windows()` for any key.
3. **The reload icon turns**, and each frame of that lays out and paints every panel too.

All of this is on the main thread. While you swipe, nothing changes, so it is smooth until you let go.

## What was measured

Both steps were first built in a throwaway copy, and run in the real app with `test-config/`. WebKit's own test functions made the swipes. Each number is the median of 10 swipes back, in two rounds, with the versions taking turns.

| Version | Longest block | Time in blocks over 16 ms | Checklist panel drawn |
|---|---|---|---|
| Debug, today | 77 ms | 680 ms | 26 times |
| Debug, step 1 | 60 ms | 686 ms | 35 times |
| Debug, steps 1 and 2 | 30 ms | 54 ms | 0 times |
| Release, today | 31 ms | 56 ms | 78 times |
| Release, steps 1 and 2 | 16 ms | 0 ms | 0 times |

- **Step 1 alone doesn't fix it.** Mods run 8 times for each swipe instead of 31, but every panel is still laid out and painted.
- **Step 2 fixes most of it.** Drawing took 91% of the main thread's time before, and 29% after. Those two were measured with Back and Forward, not with swipes.
- **Not proven:** how it feels with real fingers, and the frames of WebKit's own animation. A screen at 120 Hz has only 8 ms for a frame, so it may still drop a few.

## Step 1: run only the mods that read it (S, built)

`read(key)` was already called with exact keys, and ignored. So there was no need for the rougher keys of stage 2.

1. **`src/reactivity.rs`** gets `WhatWasRead`, a set of keys, and `note_what_is_read(&what_was_read, work)`. While `work` runs, `read(key)` adds to that set. Outside it, `read` does nothing, as today.
2. **`src/mod_runtime.rs`** keeps one `WhatWasRead` for each running version of a mod, in `CallingMod`. `while_drawing` fills it, so it also hears rows of long lists and `SiteIcon`, which read while they are drawn.
3. **`redraw_every_mod(cx)` becomes `redraw_mods_that_read(&key, cx)`.**
4. **The set is emptied only when all of the mod runs again**, where `begin_drawing` already forgets old problems. If only one view inside the mod runs again, the set grows. At worst, a mod then runs once too often.

## Step 2: reuse the panels that didn't change (S, built)

1. **`render_panel` in `src/layout.rs`** adds the mod's view with GPUI's `.cached(…)`, at full size. GPUI then repeats what it drew last, including clicks, hover and the keyboard, until that view asks to be drawn again.
2. **`init` in `src/layout.rs`** refreshes the whole window only for `Key::Theme`.
3. **The layout draws itself again** for `Tabs`, `ShownTab` and `InstalledMods`, because it shows the page and the titles of floating panels.

Frameless panels are as large as their contents, and GPUI can't reuse those. Their code runs less often, but they are still drawn with the window.

## Easy to get wrong

- **A mod that stops updating.** This happened in the first try, and 39 tests failed. If something changes just after a mod starts, its view isn't in `ScriptViews` yet, so nothing runs again, but its set is emptied. It then misses every change. Before, this was hidden, because the next change redrew everything. **So the mod's main view is refreshed directly**, and not only through that list.
- **The same for a view inside a mod** that was only just made. GPUI tells about new views when the update ends, in the order in which everything was asked for. So `ScriptViews::refresh` asks for its turn in that same queue, with `cx.defer`. When it runs, every view that was there at the change is in the list, and runs again. If the window was drawn in between, what those views read comes back into the set then.
- **A fact without `read(key)`** now leaves a panel out of date. Tabs, data mods, the theme, downloads, installed mods and site icons all have it. Anything new needs it too.
- **A mod that relied on other changes**, such as one that shows the time, no longer runs by accident. It must call `cx.notify()`. The guide for agents says so.

## Tests

Two tests checked that everything redraws, so they changed:

- `a_hundred_changes_at_once_cause_one_redraw`: its mod reads the tabs while drawing.
- `only_a_real_change_redraws`: it counts in the window itself, not in another one.

The tests in `src/mod_runtime.rs` called `redraw_every_mod`. Their mods now read something, and the tests change that.

New ones:

- **Every kind of shared data, in one browser:** `every_kind_of_change_runs_only_the_mods_that_read_it`. Ten small mods each read one thing, or nothing. A table of changes says which keys each one publishes, and exactly how often every mod runs. A new variant of `Key` doesn't compile until it has a name there, and fails without a case.
- **Long lists, and what a mod no longer reads:** `what_rows_of_a_long_list_read_counts_too` and `what_a_mod_stopped_reading_runs_it_once_more_at_most`.
- **A change just after a mod starts isn't lost, also for a view inside a mod:** `a_change_just_after_a_mod_started_is_not_lost`. It fails without the `cx.defer` above.
- **A turning reload icon doesn't draw another panel again:** `a_turning_reload_icon_does_not_draw_another_panel`.
- **Clicks, hover and typing still work in a reused panel:** `a_reused_panel_hears_clicks_hover_and_typing`.
- **The layout** reuses a panel until it asks, or the theme or its size changes: `a_panel_is_reused_until_it_asks_to_be_drawn_again`.

**Checklist step `only_what_changed_is_redrawn`:** a small panel in `test-config/`, `redraw-counter-panel`, shows how often its code ran, and reads nothing. It also writes that to the terminal, which is where the test reads it. Go back and forward on a website: its number stays the same, and the list of tabs still updates.

## Between the boxes

| Box | What changes |
|---|---|
| Change notifier | Now knows what was read, through `note_what_is_read`. `publish` and its listeners stay the same |
| Mod runtime | `redraw_mods_that_read(key)` replaces `redraw_every_mod()` |
| Layout | Nothing that others see |

[architecture.html](architecture.html), [Reactivity](09-reactivity.md) and `.claude/skills/change-mod-writing/SKILL.md` were updated in the same change.

## If it still stutters

Try it after step 2, with a real trackpad and a release build. Then, in this order:

1. **The reload icon.** It causes most of the drawing that is left: the panel with the address bar is drawn again in every frame. Turn it without drawing that panel, or start it only if a page takes longer than a moment. **Done:** see [Animations](24-animations-plan.md).
2. **The burst from WebKit.** Handle all its changes for one frame together, instead of one at a time.
3. **WebKit itself.** If the main thread is free and it still stutters, our drawing isn't the cause. Compare with the same page in an empty window that has only a `WKWebView`.
