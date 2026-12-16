# 26. Floating panels and popovers of a peeking panel: plan

Written on 16 December 2026. All of it is built, the same day. It builds on [plan 25](25-panels-that-show-at-the-edge-plan.md).

**What building it showed:**

- **The slide stays smooth** (section 2, step 4), so the floating panel moves in every frame. Measured in a release build of default-modern at 120 Hz, with 50 tabs, 60 downloads and 10 slides each. With the downloads list open, drawing a frame takes 3.8 ms (median), and 2.8 ms without. Half of the frames come 8.3 ms apart in both cases, and 95% within 12.4 ms, against 8.4 ms without the list.
- **S12 is judged with the peeking panel all the way in.** Otherwise a floating panel that stops fitting would jump in the middle of a slide.
- **The note of section 3 is made around the content**, in one place: `src/mod_runtime/start_view_mod.js` changes `Popover`, `HoverCard` and `Popup` for every view mod. `Select` shows its list in a `Popup`.
- **Only typing holds the panel now, and no longer anything that has the keyboard** (R25). A right-click gives the keyboard to the tab, and closing the menu gives it back, so the sidebar stayed until you clicked in the page. Menus don't need that rule any more, because of section 3.

**The problem, in default-modern:** hide the sidebar (`vertical-tabs`), bring it back with the mouse, and press its downloads button.

1. The sidebar slides out as soon as the mouse moves to the downloads list.
2. The downloads list is drawn on top of the sidebar. When the sidebar is docked, it is beside it.
3. A mod that shows something on hover outside its panel, such as a preview of a tab, would have the first problem too. No shipped mod does this yet.

No rule here knows about downloads, tabs or any other mod, and the author of a mod does nothing for it.

## Words

- **Panel:** an area of the window that shows a mod.
- **Docked panel:** one in a `row` or `column` of `layout.json`.
- **Floating panel:** one in `floating` of `layout.json`. The layout opens it and draws it above everything else.
- **Peeking:** a docked panel is hidden, and has slid in over the page because the mouse is at its edge.
- **Popover:** something that a mod draws itself, above everything else and also outside its panel. The components are `Popover`, `HoverCard`, `Popup` and `Select`. The layout doesn't know about them.
- **Child:** a floating panel or popover that makes its peeking panel stay. Sections 1 and 3 say which ones do.

**The idea behind sections 1 and 3: a peeking panel stays while it has an open child.** When the last child closes, the usual wait (`wait_before_sliding_out`, 300 ms) starts, unless the mouse is on the panel.

## 1. A peeking panel stays while a floating panel is open

### Why it goes wrong

The keyboard goes to the floating panel and the mouse leaves the sidebar. The layout knows that a floating panel is open, but only uses that to stop a hidden panel from sliding in.

### What should happen

- **S1.** When a floating panel opens while a panel is peeking, the peeking panel stays until the floating panel closes. Moving the mouse away doesn't hide it during that time.
- **S2.** Only a floating panel that closes on a click outside is a child. While it is open, nothing behind it can be used, so nothing behind it should move either. One with `"closeOnClickOutside": false`, such as find-in-page, stays open while you work in the page, and doesn't hold the peeking panel.
- **S3.** It doesn't matter what opened it: a button in the peeking panel, a shortcut, a menu item or a data mod.
- **S4.** If that floating panel opens another one in its place, the peeking panel still stays.
- **S5.** An action that hides the peeking panel, such as `hidePanel`, still hides it. The floating panel stays open, and moves to its corner together with the edge of the panel that goes (S10).
- **S6.** When you go to another app, a peeking panel with an open child stays, and so does the child. Without a child it slides out at once, as now (R28 of plan 25).

### Why not by who opened it

The first version of this plan noted which panel had asked for the floating panel, and passed that from the core API through the actions to the layout. A review found that this is more work and covers less:

- **A download that starts by itself** opens the downloads list beside the peeking sidebar. Nothing would hold the sidebar, so it would slide out, and by section 2 the downloads list would move away under the mouse.
- **A button that runs an action of another view mod**, which then opens the floating panel: who asked first is lost on the way.

With S3 both work. The cost: if you press Cmd+T while the sidebar peeks, it stays until the search box closes. A hidden panel can't slide in while such a floating panel is open, so this is only about a panel that was there already.

### How to build it

All of it is inside the layout.

1. In `look_at_mouse` (`src/layout/panels_at_edges.rs`), tell the rules whether a floating panel with `blocks_window` is open. That is the name in the code for "closes on a click outside".
2. `PanelAtEdge` (`src/layout/mouse_at_edges.rs`) gets `has_open_child`. While it is `true`, a panel that is open stays, also in the background (S6).
3. Run `look_at_mouse` when a floating panel opens or closes. Otherwise the peeking panel only notices at the next move of the mouse.

## 2. The corners for floating panels are beside a peeking panel

### Why it goes wrong

`bottomLeft` and the other corners are those of the area with the page. A peeking panel is drawn over that area and never moves it, so the corner is under the peeking panel.

### What should happen

The **free area** is the area of the page, without the parts that peeking or sliding docked panels are drawn over.

- **S7.** The four corners are those of the free area. So the downloads list is in the same place with the sidebar peeking as with it docked.
- **S8.** It works at every side. A panel peeking at the right moves `topRight` and `bottomRight`, and one at the top moves `topLeft` and `topRight`.
- **S9.** It is the same for every floating panel in a corner, also one that isn't a child.
- **S10.** While a docked panel slides, also with Cmd+S, the floating panel moves with its inner edge, and doesn't jump.
- **S11.** Docking a peeking panel with Cmd+S doesn't move the floating panel.
- **S12.** If the floating panel doesn't fit in the free area, such as in a narrow window, it uses the whole area of the page and covers the peeking panel, as now.
- **S13.** `center` stays the middle of the window.

With only docked panels nothing changes, because then the free area is the area of the page.

### How to build it

All of it is inside the layout.

1. `src/layout/panels_at_edges.rs` gives the edge and the visible rectangle of each docked panel that is drawn over the page in this frame. It knows both, because it draws them.
2. Take those off the area of the page. A rectangle that doesn't touch that area takes nothing off.
3. `place_floating_panel` (`src/layout.rs`) uses the free area for the corners. Where the page is, is only known while the frame is laid out, so `PlacedOverArea` (`src/layout/place_over_pages.rs`) does step 2 at that moment. It also measures the floating panel there, for S12.
4. Measure a slide in a release build, with the downloads list open and full. It is drawn again in every frame, because it moves. If that isn't smooth, move it once instead: at the start when the docked panel goes, and at the end when it comes in.

### When you hide the sidebar while the downloads list is open

The downloads list stays open and slides left with the edge of the sidebar, to the bottom left corner of the window. This follows from S10, so it needs no rule of its own.

We decided not to close it. You asked to hide the sidebar, and not the downloads list. Closing whatever is open would also close a search box that you are typing in. A click outside or Escape closes it already.

What you see depends on how you hide the sidebar:

- **Cmd+S while it is docked:** it slides out, and the downloads list moves along.
- **Cmd+S while it peeks:** it is docked, and the downloads list doesn't move (S11).
- **Its hide button:** that is a click outside the downloads list, so the first click only closes the list.

## 3. A peeking panel stays while one of its popovers is open

### Why it goes wrong

A popover belongs to its panel: the mod draws it as part of its own UI. GPUI uses that for the keyboard, but not for the mouse. There, a popover is only something that is in front.

- **`Popover`**, such as the menu when you right-click a tab, works today, but only because it takes the keyboard when it opens, and a panel with the keyboard stays (R25 of plan 25).
- **`HoverCard`** doesn't take the keyboard. Once the mouse is on it, the layout thinks that the mouse has left.
- **`Popup`** has no rule of its own for the keyboard, so it depends on what the mod does.

### What should happen

- **S14.** A popover is a child of the panel that draws it, for as long as it is open. Whether it has the keyboard doesn't matter.
- **S15.** That also holds for a popover inside another popover.
- **S16.** When a popover closes itself, the wait of 300 ms starts as for any child. A `HoverCard` does that 300 ms after the mouse has left it, unless the mod chose another time.
- **S17.** Tooltips aren't children, because you can't move the mouse onto them.
- **S18.** R25 stays, for what it is really about: typing in the panel, such as in the address field of the sidebar. R29 stays too: a click on the page ends peeking at once, also with a popover open.

### How to build it

This is the same idea as noting who opened a floating panel, but nobody has to pass anything on: whoever draws the popover is its parent.

1. **The mod runtime notes it.** When the content of a popover is drawn, the runtime notes that this panel has one open. A closed popover never draws its content. The note is cleared whenever the panel is drawn again, so it can't be left behind when a popover closes or its mod stops.
2. **The layout asks.** It asks the runtime whether a peeking panel has an open popover, and puts that in `has_open_child` of section 1. The runtime also says when the answer changes, so that `look_at_mouse` runs.

**Try this first: where the note can be made.** The components aren't ours. They come from `gpui-base` and `gpui-shell`, and neither tells us which panel has a popover open. There are two ways:

- **Around the content:** the runtime puts an invisible element of our own around the content of these four components. It is only drawn if the popover is. This needs no change to the libraries, but a place where the runtime can do it for every mod.
- **In the library:** `Popover` and `HoverCard` both draw through `Popup` in `gpui-base`, so a small change there covers three of the four. We would then keep our own version of it, or ask its authors to add it.

Use the first if it can be done in one place. If neither is small, stop and decide again, because no shipped mod needs `HoverCard` yet.

## What crosses between black boxes

- **Sections 1 and 2:** nothing.
- **Section 3, mod runtime → layout:** whether a panel has an open popover, and when that changes.

Mods, `layout.json` and actions stay the same.

## Docs to change

- `schemas/layout.schema.json`: for `position`, that the corners are beside docked panels, also peeking ones. For `closeOnClickOutside`, that a peeking panel stays while such a floating panel is open.
- `.claude/skills/change-mod-writing/SKILL.md`: one line in "Show a hidden panel when the mouse is at its edge", that it stays while a floating panel or popover is open.
- `docs/architecture.html`: the layout, and the mod runtime for section 3.

## Tests

- **The rules, without a window:** an open child holds the panel, also in the background, and the wait starts when it closes.
- **In the layout, with made-up panels:** S2 to S5, then S8 to S13 with a peeking panel at each side. For S10, also hide a docked panel with a floating panel open, and look in the middle of the slide and at the end.
- **In default-modern:** peek, press the downloads button, move to the downloads list and wait 1 second. Both are there, and the list is where it is with the sidebar docked. Press outside. The list closes, and then the sidebar slides out.
- **For section 3:** a made-up mod with a `HoverCard` and a `Popup` that reach outside its panel. The right-click menu of a tab still works.
- **One step in the checklist.** Its list of tabs has no button that opens a floating panel. So add a small mod to `test-config/`, in a hidden docked panel at the bottom, with a button that opens a floating panel at `bottomLeft`, and a `HoverCard`.

## Order

1. **Sections 1 and 2 together.** They are all inside the layout, and fix both problems with the downloads list. Measure the slide with the downloads list open before going on.
2. **Section 3 after that.** It starts with finding out where the note can be made. If neither way is small, stop there and decide again. Sections 1 and 2 don't need it.
