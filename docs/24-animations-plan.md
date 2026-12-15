# 24. Animations

The turning icon was built on 15 December 2026, in a simpler form than the plan below.

## What was built

- **`.rotates(isOn, duration?, stop?)`** on `IconButton`, and on the new `Icon`. `duration` is the milliseconds of one turn: at least 200, 800 by default, and at most an hour. `stop` is `"ease-out"`, the default, or `"none"`.
- **`.turning()` is gone**, without another name for it.
- **No panel is drawn while an icon turns.** The address bar is drawn three times for one page: when it starts to load, when it has loaded, and when the icon has landed. Measured in a test, which also checks it.
- **A short section about rotating an icon** in the guide for agents. It doesn't mention `.transition()`.

All of it is in `src/styled_components_for_mods/rotating_icon.rs`. If GPUI gets animations with a start, only that file changes.

## What was decided

- **No slow start.** It turns at full speed from the first frame, and begins upright because its first angle is chosen to fit.
- **The landing slows down evenly**, from the speed and angle that the icon has. It needs twice the time that the same distance takes at full speed: 0.4 to 2 seconds.
- **In the first seconds after the app starts**, a landing can be quicker or slower than that. There is no second way to draw it then.
- **If it must turn again while it lands**, it goes on from its angle.
- **Two plain values instead of `{ duration, stop }`.** gpui-shell can't pass an object to a component. `.rotates(isBusy, undefined, "none")` changes only how it stops.
- **`Icon` has an optional `.id()`.** Without one, it is known by its place in what the mod draws, so it begins again if something before it comes or goes.
- **GPUI's clock is asked for when the first icon turns.** If the app is already open for days by then, the landing can begin with a small jump: 2 degrees for each day.
- **Not built:** `.pulses()`, animating closed tabs or spaces, and a list that keeps rows. `.spring()` isn't in the guide.

Everything below is the plan as it was. Where it differs, the above is right.

## The plan

It is about the reload icon first, and then about what mods can animate.

**The answer: we don't need a library.** GPUI can already turn, fade, move and grow an icon after it was painted, without drawing any panel again. Nothing uses that yet, also not gpui-component or gpui-shell. So:

1. **The reload icon uses it.** The change stays inside the styled components box. It keeps its gentle start and upright landing.
2. **Mods get it as `.rotates(isOn)`**, on `IconButton` and on a new `Icon`.
3. **For everything else, agents learn about `.transition()` and `.spring()`.** gpui-shell has them, mods can use them today, and our guide never mentions them.

In this document, **measured** means in a throwaway copy of the real app, **read** means in the source, and **inferred** is my own reasoning.

## Why the icon lags

**Each frame in which it turns draws the panel around it again, and the window's layout too.** Read:

1. `find_angle_of_icon` in `src/styled_components_for_mods/turning_icon.rs` calls `window.request_animation_frame()`. At the next frame, that tells the view it is in, which is the whole mod, that it changed (`window.rs` in gpui-pre, `request_animation_frame`).
2. GPUI then marks that view and **every view around it** as changed (`mark_view_dirty`, `window.rs:2793`). Here that is the address bar's mod and our `Layout`.
3. `Layout::render` runs: every row, column, floating panel and message is made and laid out.
4. The address bar is made again from what its JavaScript said last, then laid out, prepainted and painted: all its buttons, the address field and the icon. Its JavaScript doesn't run.
5. Every other panel is reused, thanks to [plan 23](23-redraw-only-what-changed-plan.md). But what it painted is still copied into the new frame, one shape at a time.
6. The whole window is sorted and sent to the GPU.

**A view of its own for the icon doesn't help.** GPUI can reuse a view only if nothing inside it changed, and a changed view draws everything in it again (`view.rs:553`). Herdr found the same, and says so in a comment (`src/window.rs:5483`).

### What it costs

Measured on an M6 MacBook with the icon turning all the time, at 120 frames a second. A frame has 8.3 ms. These are typical numbers for one frame, on the main thread.

| | Drawing today | Moving it after painting | Then sending to the GPU |
|---|---|---|---|
| Release, default layout | 0.96 ms | 0.0015 ms | 0.13 ms |
| Release, `test-config` | 1.85 ms | 0.003 ms | 0.1 to 0.6 ms |
| Debug, default layout | 2.1 ms | 0.007 ms | 0.3 to 1.3 ms |
| Debug, `test-config` | 3.1 ms | 0.008 ms | 0.2 to 1 ms |

All work of the app, as a share of one processor core:

| | Today | Moving it after painting |
|---|---|---|
| Release, default layout | 21% | 9% |
| Release, `test-config` | 32% | 10% |
| Debug, default layout | 37% | 19% |
| Debug, `test-config` | 45% | 22% |

**So the icon alone doesn't miss frames.** It takes 12 to 37% of each one, just when a page changes and WebKit, mods and panels need the main thread too. Inferred: that is what makes it stutter, and a moving icon also shows every pause that you would otherwise not see.

**What this doesn't fix:** going back runs the mods that read the tab. In a debug build with `test-config`, the main thread was blocked for more than 16 ms at 23 moments in 24 seconds of going back and forward, **also with an icon that never turned**. The longest was 35 ms. I couldn't compare the three versions fairly while pages load: macOS slowed down or hid the test window, because it wasn't in front. So that the lag is gone is likely, but not proven.

## The smallest thing that can be redrawn

**Nothing has to be.** `Svg::with_timed_transformation` (`svg.rs:83`) paints an icon once. Before each frame, the window changes that one shape's angle, size, place or opacity, and shows the same scene again.

- **It works through `.cached(…)`.** Read: a reused panel keeps its animations (`Scene::replay`, `scene.rs:286`). Measured: in the real address bar, 0 panels were drawn in 6 seconds of turning at 120 frames a second.
- **The GPU still draws the whole window** for each frame. GPUI can't send only a part. That is the 9% that stays.
- **If the main thread is blocked, the icon still stops**, because it is moved there too.

Its limits, read in the source:

- Only icons and other one-colour SVGs. Not text, boxes, pictures or groups.
- It repeats forever, on one clock that starts with the app. It has no start, no end, and can't change speed.
- Five curves: even, speeding up, slow at both ends, slow at the end, and a heartbeat.
- Clicks stay where the icon was painted.

### Keeping the gentle start and landing

The clock can't be started, but how long one round takes can be chosen, so that a round begins exactly now. So each motion has up to three parts, each painted once: **speed up, turn evenly, slow down to upright.** "Speeding up" played backwards is exactly our even slowing down.

That draws the panel about 5 times for each page. Today it was roughly 110 times for each small page (measured). I built this with only public functions of GPUI, and then calculated the same motion in a separate script for thousands of starts, stops and restarts, also when the main thread is up to 30 ms late:

- It always lands exactly upright, 0.65 to 1.5 seconds after the page has loaded. Today that is at most 1.1 seconds.
- It never visibly jumps, with two things to get right:
  - **Round the length of a turn down, in whole nanoseconds.** Otherwise the icon shows a wrong angle for one frame. My first version did.
  - **In the first 30 seconds after the app starts**, the rounds don't fit well enough, and a restart during a landing can jump by about 20°. Draw it as today during that time.

GPUI doesn't say when its clock started. One invisible `Animation::repeat_synced`, drawn once soon after the start, tells us. It is a trick, so it belongs in one function with a test. A small request to GPUI could replace it.

## Options

| | Fixes the cause | Keeps the motion | Cost |
|---|---|---|---|
| 1. Turn only if loading takes longer than a moment, or at 30 frames a second | No, only less often | Partly | S |
| 2. Turn evenly with `with_timed_transformation`, as Herdr does | Yes | **No**: it jumps at the start and the end | S |
| **3. The same, in three parts** | **Yes** | **Yes** | **S to M** |
| 4. Give the icon a view of its own | No, see above | Yes | S |
| 5. An animation library | No: it calculates angles, but GPUI would still draw the panel for each one | Yes | M |
| 6. A macOS layer above the window, moved by macOS itself | Yes, even while the main thread is blocked | Yes | L: clipping, hover colours, order and pictures from `shot` become our work |
| 7. Change GPUI, so that it can move more than icons | Yes | Yes | L, and then we keep our own copy of GPUI |

**Recommended: 3.** Option 2 is the fallback if 3 turns out to be fragile. Option 7 is only for [later](#animations-everywhere-later).

**We also have a library already.** gpui-base, which we ship, has transitions, springs, steps, keyframes, sequences and staggering, for Rust code. Another one would only add a second way.

## What is there already

| | Can animate | Each frame draws | From JavaScript | In a reused panel |
|---|---|---|---|---|
| GPUI `Svg::with_timed_transformation` | Angle, size, place and opacity of an icon, forever | **Nothing** | No | Works, and the panel stays reused |
| GPUI `with_animation`, springs | Anything an element has | The panel and the layout | No | Works, but the panel is drawn |
| gpui-shell `.transition()`, `.spring()` | `opacity`, `width`, `height`, `left`, `top`, in pixels | The panel and the layout. No JavaScript | **Yes**, on a `div` | The same |
| gpui-base `motion` | Numbers, sizes and more, with every usual curve | The panel and the layout | Only through gpui-shell | The same |
| gpui-component: `Spinner`, `Skeleton`, `Progress`, `Sheet` | Their own look | The panel and the layout | No, we didn't turn those on | The same |

- The advice in GPUI's docs to use `with_animation` is about respecting "Reduce motion". It doesn't draw less than we do today. `with_max_fps` only makes it draw less often.
- `.transition()` starts when a value changes. The first value shows at once, so something new doesn't fade in by itself.
- gpui-base reads "Reduce motion" from macOS when the app starts, and all of these then stand still or jump to the end. A change while the app runs isn't noticed.

## What Herdr does

Read in `herdrdev/herdr-app` at `3b155aa`, the same version as in [the research on the mod runtime](research/mod-runtime.md).

- **It uses the same function of GPUI.** Mods write `svg(…).spin(900)`, and a repeated fade of a plain icon also runs after painting (`svg_animation`, `crates/herdr-shell/src/materialize.rs:3260`).
- **It limits a spin to 10 frames a second**, and such a fade to 30. Its spin starts and stops suddenly.
- **Mods also have** `.frames(["⠋", "⠙"], 90)`, which shows texts in turn, `.loop("opacity", { from, to, period })`, `.transition()` and `.spring()`. Except for plain icons, those draw the mod again.
- **Its guide says**: "Animate natively, never with a timer", and keep animated views small (`defaults/AGENTS.md:1307`).
- It could add `.spin()` to every `svg` because it has its own copies of gpui-shell and GPUI. We don't, so ours are on components of `core/ui`.

## What a mod author writes

**The reload button.** Only one line changes:

```js
return IconButton.new("reload", "rotate-cw").small().tooltip("Reload").disabled(!tab)
  .rotates(tab?.live === "loading")
  .on_click(() => reloadTab(tab.id));
```

**An icon without a button**, half as fast:

```js
import { Icon } from "core/ui";

Icon.new("loader-circle").size(14).rotates(isSaving, 1600)
```

**A folder that opens smoothly.** This works today:

```js
div().id(`tabs-of-${folder.id}`).overflow_hidden()
  .h(isOpen ? folder.tabs.length * 34 : 0)
  .transition("height", 200)
  .children(folder.tabs.map(renderTab))
```

**A panel that slides and fades in when a button is pressed.** This works today:

```js
div().id("details").relative().left(this.isShown ? 0 : 20).opacity(this.isShown ? 1 : 0)
  .transition("left", { duration: 200, easing: "ease-out" })
  .transition("opacity", 200)
```

## What is configurable

| | Default | Change it with |
|---|---|---|
| One turn | 800 ms, as today | The second value of `.rotates()`, at least 200 |
| Speeding up | 300 ms, as today | Nothing. It is part of our look |
| Landing | Slows down in the last 0.4 turn, upright | Nothing |
| `.transition()` | No default. The guide suggests 150 to 250 ms | `duration`, `delay`, and `easing`: `linear`, `ease-in`, `ease-out`, `ease-in-out` |
| `.spring()` | 250 ms, without bouncing | `response`, `damping` |
| "Reduce motion" in macOS | Icons stand still, changes happen at once | macOS |

All times are in milliseconds, because gpui-shell's are.

## How much we could build in

- **Cheap, because nothing is drawn again:** an icon that turns, fades, pulses, moves a little or grows, repeated, and one-time versions with the trick above.
- **Fair, if the panel is small:** `opacity`, `left` and `top` of anything, once. About 2 ms for each frame in a release build, with 25 tabs in the panel.
- **The same price today, but easy to make expensive:** `width` and `height`. In GPUI both kinds lay out the whole panel again. But a new size also moves what is around it.
- **Expensive:** anything in a panel with hundreds of rows, and anything that changes the size of a website. A heavy page needs 250 ms for that ([live resizing](research/live-resize-test.md)).
- **Needs code of ours:** colours, entering and leaving, and knowing when an animation is done. gpui-base has the calculations.
- **Not possible without changing GPUI:** turning or scaling anything but an icon, blur, and moving a group after it was painted.

**Never repeat forever what draws a panel.** Even an icon that only moves after painting costs about 9% of a core, because the window is shown 120 times a second. So only for something that is really busy.

## What the user's agent needs to be told

In `SKILL.md`, a short section:

```md
### Animations

- **Busy:** `IconButton` and `Icon` have `.rotates(isBusy)`. Use a round icon. With `false` it finishes its turn, so call it at each `render()`.
- **A change:** set the new value, and say how it gets there: `.h(isOpen ? 200 : 0).transition("height", 200)`. Works on a `div` with an `.id()`, for `opacity`, `width`, `height`, `left` and `top`, in pixels. To animate a component, put a `div` around it.
- Use 150 to 250 ms and `ease-out`. Move things by at most 20 pixels. Animate one thing at a time.
- Something new can't fade in by itself: draw it once with the old value, then change it.
- **Never animate with a timer or `cx.notify()`.** That runs your code for every frame.
- Nothing may repeat forever unless something is busy, and then only an icon.
- `Reduce motion` in macOS is respected by itself. Never depend on an animation to show something.
```

Also one line in `src/mod_finder/index_for_agents.md` that points there. The types of `core/ui` are made from the descriptions in Rust. `schemas/` doesn't change.

## Which boxes change

| Box | What changes |
|---|---|
| Styled components | `IconButton.rotates(isOn, milliseconds)`, and a new `Icon`. `.turning()` keeps working. Inside: the icon is painted by us instead of by gpui-component's `Icon`, which can't pass on the animation |
| Component library | `reload-button.js` calls `.rotates()` |
| Mod finder | The guide for agents |

No other box changes. In [architecture.html](architecture.html), the styled components get the new names.

## Steps

1. **The reload icon is moved after painting (S to M).** Rewrite `turning_icon.rs`, with the same `.turning()`. This fixes the cost, and nothing else changes.
2. **`.rotates()` and `Icon` (S).** With the reload button, the types, the map and [the component library](21-component-library.md#the-turning-icon).
3. **The guide for agents (S).** Also for `.transition()` and `.spring()`, with the examples above, tried in a mod.
4. **Only if you want it: `.pulses(isOn)` (S)**, for an icon that fades in and out.

Then try it with a real trackpad, as plan 23 says. If it still stutters, the next cause is the burst of changes from WebKit, not the icon.

## How to test it

- **The motion**, as plain numbers: no jumps, upright at the end, smooth if it must turn again while it lands, also if a part starts 30 ms late. Like the tests in `turning_icon.rs` now.
- **A turning icon doesn't draw its own panel.** Put a long list in the same panel, which says when it is drawn: at most 6 times for one page, however long it loads. Today's test checks only other panels.
- **The clock**: the trick gives the right time, so that a new version of GPUI can't break it silently.
- **"Reduce motion"**: no frames are asked for.
- **`the_reload_button_turns_while_a_page_loads` must change.** It counts asked-for frames, and there are none any more. Let it look at the parts of the motion instead.
- **Checklist step** in `test-config/`: the step "See the reload button turn" stays. Add a folder that opens smoothly to one of the panels there, with a test.

## Animations everywhere, later

Not part of the first version. The question was what would be in the way.

**In short: most of it is possible today, one panel at a time, if the panels are small.** The real blocker for "everywhere" is that GPUI can't move a painted group. Every frame lays out the whole panel again.

Measured in a release build, with the `.transition()` of today and no JavaScript for each frame unless noted. The window was in the background, so macOS ran it at about 30 frames a second, and the times may be a little high. A frame at 120 Hz has 8.3 ms.

| | Typical | Slowest 5% |
|---|---|---|
| One of 25 tabs closes, and the rest move up | 1.9 ms | 2 to 5 ms |
| One of 200 tabs closes | 6.9 ms | 8 to 11 ms |
| Two lists of 25 tabs slide | 1.9 ms | 2 to 3 ms |
| Two long lists of 500 tabs slide | 3 ms | 3 to 7 ms. **JavaScript runs in each frame** |
| One of 25 tabs closes, debug build | 8 ms | 9 to 19 ms |

### A closed tab animates away

- **Works today:** the mod keeps the closed tab in its own list for 200 ms, gives it height 0 and opacity 0 with `.transition()`, and then forgets it with a timer. The rows below close the gap by themselves, because the layout runs in each frame.
- **Missing:**
  - **Something that keeps it on screen.** The tab is gone from `getOpenTabs()` at once, and what a mod doesn't describe isn't drawn. Each mod must remember the old row itself. **Ours to build:** a list in `core/ui` that keeps the last picture of a row that left. Size M. gpui-base's `Presence` has the timing, but not the keeping.
  - **Knowing when it is done.** gpui-shell doesn't say, so it takes a timer. Ours can hide that.
- **In a `uniform_list` it isn't possible**, because every row has the same height there. `gpui-kit`'s other list measures each row, but I didn't try it.

### Switching between spaces

- **Works today:** two lists beside each other in a box that cuts them off, and `.transition("left", …)` on both. Text, icons and clipping move along, and so do clicks.
- **Missing:**
  - **Nothing, for normal lists.** A long list asks JavaScript for its rows in each frame, twice here. That went well with short rows. **Ours to build** if it doesn't: keep the rows while it slides.
  - **Following a finger.** Mods hear `on_scroll_wheel`, with the distance and whether the fingers are still down. But each movement runs the mod's code. **Ours to build:** a box in `core/ui` that follows the fingers in Rust, and only says which side it landed on. Size M to L.
- **The page doesn't have to move**, because only the tabs do.

### The questions behind it

- **A row that moves because something else changed.** gpui-shell doesn't tell a mod where a row is, except in mouse events. Our own element in Rust can: it sees its old and new place while it is laid out, and can draw itself in between (`with_element_offset` is public). So reordering can animate with what is there. Ours, size M. The panel is still laid out in each frame.
- **Moving or fading a whole group after it was painted.** **This needs a change in GPUI.** Only icons have an angle and a size there. Boxes, shadows, pictures and the order of shapes have nothing like it. A reused panel is even drawn again if only its place changes, because its place is part of what must match (`view.rs`). The smallest useful change: let a painted group have an offset and an opacity, applied before each frame as for icons. Size L, best done together with GPUI's makers.
- **Interrupting and reversing** works: a new target starts from where it is now, and a spring keeps its speed (read in gpui-base).
- **Clicks on moving things.** With `.transition()` they follow, because the layout really changes. After painting they don't, which is fine for an icon that turns and wrong for a list that slides.
- **Web pages.** WebKit draws them below our window, in a view of macOS. GPUI gives that view only a place, a size and a rectangle that cuts it off.
  - Panels can move over it, at the normal price.
  - The page itself could slide, because then it isn't laid out again. Inferred, not tried.
  - Changing its size in each frame isn't realistic for heavy pages.
  - Fading, scaling or rounding it isn't possible through GPUI. The web engine box could show a picture of the page, or ask macOS. Ours, size L.
- **Many things at once.** Every panel that has something moving is drawn in each frame, and the costs add up. Many icons cost nearly nothing extra. Below 8.3 ms, 120 Hz is realistic for one or two normal panels in a release build, and not in a debug build.
- **Slower frames we don't choose.** GPUI goes to 30 frames a second in the background and in Low Power Mode, and to 60 if the Mac is hot. Animations must be based on time, not frames. All of these are.
- **"Reduce motion"** must jump to the end. Built-in ones do. Anything that keeps a closed tab on screen must forget it at once then.

### Does this plan lead there?

**Yes, and nothing has to be thrown away.** Mods say what should happen, such as `.rotates(isBusy)` or a new height with `.transition()`, and never how it is drawn. If GPUI can move groups one day, the same lines get cheaper. The motion in three parts works for a group too. Only the trick with the clock may go.

## What isn't possible

- **Redrawing only the icon on the GPU.** Requirement 1 is met for layout and painting, but the whole window is shown again for each frame.
- **`.rotates()` on every element.** Only on `Icon` and `IconButton`. On `svg()` it would need a change in gpui-shell, and on text or boxes in GPUI.
- **Redrawing only what moves, for `.transition()`.** Its whole panel is drawn. So requirements 1 and 3 conflict here: the existing way is easy and complete, but draws more than it must.
- **An icon that turns on while the main thread is blocked.**
