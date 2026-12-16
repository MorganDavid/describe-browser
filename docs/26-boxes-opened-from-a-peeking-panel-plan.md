# 26. Boxes that are opened from a peeking panel: plan

Written on 16 December 2026. Nothing is built yet. It builds on [plan 25](25-panels-that-show-at-the-edge-plan.md).

**The problem, in default-modern:** hide the list of tabs, bring it back with the mouse, and press the downloads button at its bottom. Two things go wrong:

1. The list slides out as soon as the mouse moves to the downloads box.
2. The box is on top of the list, and not beside it as when the list is docked.

Each has its own section and its own rule. Neither rule knows about downloads, tabs or any mod, and the author of a mod does nothing for it.

- **Who opened a box** decides what stays: section 1.
- **Which panes are visible** decides where a box goes: section 2.

Words: a **pane** is a panel in a row or column of `layout.json`. It **peeks** while it is hidden and the mouse has brought it in over the page. A **box** is a panel in `floating`.

They can be built separately. Build section 1 first, because without it the list is gone before you see where the box is.

## 1. A pane stays while a box that it opened is open

### Why it goes wrong

The layout draws the box, so it knows that it is open. It doesn't know that the box has anything to do with the list. The keyboard goes to the box, the mouse leaves the list, and after 300 ms the list slides out.

### What should happen

- **S1.** A peeking pane stays while a box that it opened is open, wherever the mouse is.
- **S2.** Only a box that closes on a click outside counts. One with `"closeOnClickOutside": false`, such as find-in-page, is made to stay open while you work in the page, so it would hold the pane there too.
- **S3.** A box that something else opened doesn't count: a shortcut, a menu item, or a download that started by itself.
- **S4.** If that box opens another box, the second one belongs to the same pane.
- **S5.** It also counts if the pane asked a data mod to do something, and that opened the box. It doesn't count if the data mod opened it because of an event.
- **S6.** When the box closes, the usual wait of 300 ms starts. The pane stays if the mouse is over it.
- **S7.** An action that hides the pane, such as Cmd+S after it was pinned, still hides it. The box stays open.
- **S8.** With the pane and its box open, going to another app leaves both. Without a box, the pane still slides out at once (R28 of plan 25). **This is my suggestion, and still yours to decide.** Otherwise the box would be left there alone.

### How to build it

Every action already has a `Cause` (`src/causes.rs`), which says which mod asked. It is dropped just before the layout opens the box. So:

1. **Note the pane in the cause.** The cause gets the ID of the panel where it began. The ID of the mod isn't enough, because one mod can be in two panels. `CallingMod` in `src/mod_runtime.rs` has it already, and `find_cause` in `src/core_api_for_mods.rs` passes it on.
2. **Keep it through a data mod.** It travels with the `Chain` from an action to what that action asks for (S5). `src/data_mods.rs` makes the next step of a chain in one place, for actions and events alike. For an event it must leave the panel out.
3. **Give it to the layout.** `pass_on` in `src/actions.rs` calls `open_floating_panel(mod ID, opened by)`. Without a panel, such as for a shortcut, that is `None`.
4. **Remember it.** `OpenFloatingPanel` in `src/layout.rs` gets `opened_by: Option<panel ID>`.
   - If a box asked for it, use what opened that box. Do this while opening, because opening a box closes the one before it (S4).
   - If the box was open already, the last one that asked counts.
5. **Use it.** In `look_at_mouse` in `src/layout/panels_at_edges.rs`, a pane is kept open if an open box with `blocks_window` was opened by it. `PanelAtEdge` already has `is_kept_open`, which the keyboard uses. S8 needs one that also counts in the background, so add `has_open_box` to it, and one case to the rules in `src/layout/mouse_at_edges.rs`.
6. **Look again** whenever a box opens or closes, or the pane would only notice with the next move of the mouse (S6).

### What it doesn't solve

A mod can draw a popup of its own that opens on hover and reaches outside its panel. The layout never hears of those. The mod runtime would have to say so. No shipped mod has one, so this waits until one is needed.

### What crosses between boxes

- **Core API → actions:** the cause also says in which panel it began.
- **Data mods:** a chain keeps that panel through an action, and not through an event.
- **Actions → layout:** `open_floating_panel` also takes the panel that asked.

Nothing changes for mods, `layout.json` or agents.

### Tests

- The rules, without a window: held by a box, also in the background, and the wait after it closes.
- In the layout: S1, S2, S3, S4 and S7, with made-up panels.
- Through a data mod, for an action and for an event: S5.
- In default-modern: peek, press the downloads button, move to the box, wait 1 second. Both are there. Press outside: both go.

## 2. Corners are those of the space that no pane covers

### Why it goes wrong

The corners of a box, such as `bottomLeft`, are the corners of the page. While the list is docked, the page begins where the list ends. While it peeks, the page stays as wide as it was, because a peeking pane never moves it. So the corner is under the list, and the box is drawn over it.

### What should happen

- **S9.** The corners are those of the **free space**: the area of the page, without what visible panes cover of it.
- **S10.** A pane that peeks covers the page, so a box in a corner at its side moves further into the window. It is then where it would be if the pane was docked.
- **S11.** It works at every side: a pane at the right moves the boxes in both right corners, and one at the top those in both top corners.
- **S12.** It is the same for every box in a corner, whoever opened it. So no such box covers a pane.
- **S13.** While a pane slides, the box moves with its edge, also with Cmd+S. It never jumps.
- **S14.** Pinning a peeking pane doesn't move the box.
- **S15.** `center` stays the middle of the window.
- **S16.** A box is never larger than the free space, as it is never larger than the page today.

With only docked panes nothing changes, because the page then is the free space already.

### How to build it

All of it is inside the layout box.

1. **Know what each pane covers.** For every pane that is drawn over the page, `src/layout/panels_at_edges.rs` gives its edge and the rectangle that is on screen in this frame. It has both already, because it draws them. For a docked pane that slides, the rectangle is in its own row or column, and not along the whole window.
2. **Take that off the area of the page.** For a pane at the left, the free space begins at the right of its rectangle, and so on for each side. A rectangle that doesn't touch the page takes nothing off. This happens for a pane that peeks over another docked pane.
3. **Place the box in what is left.** `place_floating_panel` in `src/layout.rs` uses `area_of_pages` for the corners. It should use the free space. Where the page is, is only known while the frame is laid out, so `PlacedOverArea` in `src/layout/place_over_pages.rs` has to take the rectangles off at that moment.
4. **Measure a slide with the downloads box open**, with a long list in it, in a release build. The box is drawn again in every frame, because it moves. If that isn't smooth, the box moves once: at the start when the pane goes, and at the end when it comes in.

### Docs to change

- `schemas/layout.schema.json`, `position`: the corners are those of the space beside the panes.
- `.claude/skills/change-mod-writing/SKILL.md`, if it says where the corners are.
- `docs/architecture.html`, for the layout box, and for what section 1 changes between boxes.

### What crosses between boxes

Nothing. `layout.json` keeps the same names. A box in a corner only moves while a pane is over the page.

### Tests

- In the layout, with a made-up pane at each side: S10, S11, S12 and S15. Also S13 in the middle of a slide, and S14.
- In default-modern: the downloads box is in the same place with the list peeking as with the list docked.
- **One checklist step for both sections.** The list of tabs of the checklist has no button that opens a box. So add a small mod in `test-config/`, in a hidden pane at the bottom of the window, with a button that opens a box at `bottomLeft`. The step: "Bring it in with the mouse, press the button, and move to the box. The pane stays, and the box is above it. Press outside, and both go." This also shows that the rules aren't only for the downloads button.
