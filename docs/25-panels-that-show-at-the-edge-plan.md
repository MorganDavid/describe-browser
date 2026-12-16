# 25. Hidden panels that show when the mouse is at their edge: plan

Written on 16 December 2026, and built the same day.

## What we found while building it

- **The page doesn't follow Cmd+S.** We tried it on three pages. Each slide froze the page for about 130 ms, and typically left it 80 to 180 pixels behind. So we use the second choice of step 10: the panel slides over the page, and the page is resized once. The app then draws about 120 frames a second.
- **One frame of a slide takes 2 to 4 ms, typically**, with 50 tabs, in a release build on an M4 MacBook Pro. The first takes 10 to 22 ms, which misses the target of 4 ms. Sliding a clip over a still panel wouldn't help, because GPUI also draws a view again when its clip changes. Instead, a slide goes on by at most 17 ms per frame (`longest_step_of_slide`), so a slow frame delays it a little and it never jumps.
- **Moves over a web page do reach GPUI.** Nothing has to be asked while no panel is there.
- **`MouseExitEvent` has the real position outside, but `window.mouse_position()` doesn't.** That is the position of the last event. So `src/layout/where_mouse_is.rs` asks macOS.
- **The layout can't see a menu of a mod that is drawn outside its panel.** Menus and lists of choices take the keyboard, so R25 keeps the panel there. Something that opens on hover and reaches outside the panel doesn't. No shipped mod has that.
- **The names in the struct are in lower case**, as Rust wants. It also has `darkness_of_shadow`.
- **Not tried with a real mouse:** a drag that goes out of the window, full screen, and edges other than the left. Tests with made-up events cover the first and the last.

**The goal: hide the list of tabs with Cmd+S, move the mouse towards the left side of the window, and the list slides in over the page.** As in Arc, it must be easy: it also works when the mouse overshoots a window that isn't full screen.

Decided:

- **The core does it**, inside the layout box. No mod, no hook and no new action. A hook for mods can come later, on the same detection.
- **It is turned on per panel** in `layout.json`, with `"autoShowOnHoverIfHidden": true`.
- **Every number is a named value in one Rust file**, so that the feel can be tuned without touching anything else. Not in `settings.json` for now.
- **Every edge**, not only left and right, as long as it is just as easy.
- **Not while the browser is in the background** (R10). Open to change after trying it.
- **A click on the page closes it** (R29).
- **Cmd+S is animated in the same work**, for every docked panel that touches an edge, with or without the setting. See [step 10](#step-10-animate-showing-and-hiding-a-docked-panel). It can be left out if it turns out to be much more work.

How smooth each must be:

- **Peeking must never stutter, and the page must never move.** It is used many times a day: hover the left side, pick a tab. This comes first.
- **Cmd+S should be as smooth.** A little stutter there is tolerable if it can't be avoided.

In this document, **read** means in the source, and **inferred** is my own reasoning. Only what is in the section above was measured.

## Words

- **Docked**: the panel is in its row or column and takes space. This is "shown" today.
- **Hidden**: it isn't drawn and takes no space. Its mod keeps running.
- **Peeking**: it is hidden in the layout, but drawn over the page at its edge. This is new.
- **Its edge**: the side of the window that the panel touches when it is docked.
- **Beyond its edge**: outside the window, on that side.

## What exists today

- `showPanel`, `hidePanel` and `showOrHidePanel` flip `hidden` on the panel's entry in the layout tree (`src/layout/layout_file.rs`). Cmd+S runs `vertical-tabs.showOrHidePanel`.
- A hidden panel isn't drawn. Everything beside it takes its space in the same frame, without animation (`render_split` in `src/layout.rs`).
- Its view and size are kept, and its mod keeps running.
- An action of a hidden view docks its panel first (`bring_on_screen` in `src/actions.rs`).
- Floating panels are already drawn over the pages and get the mouse there (`render_floating_panels`, `src/layout/place_over_pages.rs`).

## Requirements

### Which panels

- **R1.** Only a panel in a `row` or `column` with `"autoShowOnHoverIfHidden": true`. Without it, nothing changes from today.
- **R2.** The edge isn't written down. It follows from where the panel is:
  - In a `row`, the first entry touches the left edge and the last touches the right.
  - In a `column`, the first touches the top and the last touches the bottom.
  - Through nested rows and columns, a panel touches an edge if every row or column around it does. Hidden entries beside it don't count as being in the way.
  - If it touches two, the one across its own row or column wins: left or right in a `row`, top or bottom in a `column`.
- **R3.** A panel with the setting that touches no edge gets a problem above the page, like other mistakes in `layout.json`. It then never peeks.
- **R4.** If several hidden panels share an edge, only the first in `layout.json` peeks.
- **R5.** The shipped layout turns it on for `vertical-tabs`.

### When it slides in

A hidden panel starts to peek when any of these happens:

- **R6. Near the edge, inside the window.** The mouse is within `DISTANCE_FROM_EDGE_INSIDE_WINDOW` of its edge. This covers full screen, and a window at the side of the screen, where the mouse stops in the window's first pixel.
- **R7. Leaving through the edge.** The mouse leaves the window, and is then beyond that edge. This covers a smaller window and a fast mouse, which skips R6.
- **R8. Already there.** The mouse is beyond that edge and within `DISTANCE_BEYOND_EDGE_THAT_COUNTS` of it when the app comes to the front.

And none of these stops it:

- **R9.** A mouse button is held. Selecting text towards the edge must not open it.
- **R10.** The app isn't in front.
- **R11.** A floating panel that blocks the window is open, or a line between panels is being dragged.
- **R12.** `WAIT_BEFORE_SLIDING_IN` hasn't passed since R6 became true. It starts at 0. R7 never waits.

**Level with the window** means not above its top or below its bottom, with `SLACK_BESIDE_WINDOW` added at both ends. For the top and bottom edges, read left and right. A corner counts for both edges that meet there.

### While it peeks

- **R13.** It is drawn over the page, at its edge, over the full height of the window for left and right, or the full width for top and bottom.
- **R14.** It has the size it last had when docked, or `size` from `layout.json` if it never was. `min` and `max` still hold.
- **R15.** The page keeps its width, height and place, while the panel slides in, while it is open, and while it slides out. The panel floats above the page. Nothing on a website moves.
- **R16.** It is above the pages and the docked panels, and below floating panels and the messages about the browser.
- **R17.** It has a shadow on the side towards the page, and the line that a docked panel has there.
- **R18.** Clicks, scrolling, typing and menus in it work as when docked. The page under it gets nothing.
- **R19.** Its mod isn't told. It draws exactly what it draws when docked.
- **R20.** It can't be resized by dragging.
- **R21.** The window's buttons get the same room in it as when it is docked.
- **R22.** It counts as on screen, so an action of its view doesn't dock it.

### When it stays

It keeps peeking while any of these is true:

- **R23.** The mouse is over the panel.
- **R24.** The mouse is beyond its edge, level with the window, and within `DISTANCE_BEYOND_EDGE_THAT_COUNTS`.
- **R25.** A text field in the panel has the keyboard. At first, anything in the panel that had it counted. [Plan 26](26-children-of-a-peeking-panel-plan.md) changed that.
- **R26.** A menu or tooltip of the panel is open, or a mouse button that was pressed in the panel is still held.

### When it slides out

- **R27.** When nothing in R23 to R26 has been true for `WAIT_BEFORE_SLIDING_OUT`. If one becomes true again in that time, it stays and the wait starts over.
- **R28.** At once, without the wait, when the app goes to the background.
- **R29.** At once when a page gets a click, or when Escape is pressed while the panel has the keyboard. The keyboard goes back to the page.
- **R30.** If the mouse comes back while it slides out, it slides in again from where it is.

### The actions

- **R31.** `hidePanel` on a peeking panel slides it out at once. On a docked one, it hides it: with the slide of step 10 if that is built, at once otherwise.
- **R31a.** After any hide by an action, the panel doesn't peek again until the mouse comes to its edge. If it was there already, it must first leave. So Cmd+S on a docked panel, with the mouse over it, hides it straight away, and it stays hidden. At first, the mouse had to leave the whole area of the panel. Then going straight from its hide button to the edge did nothing. R8 only counts when the app comes to the front.
- **R32.** `showPanel` on a peeking panel docks it: it stays where it is, and the page gets narrower in one step.
- **R33.** `showOrHidePanel` on a peeking panel does the same as `showPanel`. So Cmd+S while it peeks pins it.
- **R34.** Loading the layout again ends any peeking, as it ends hiding today.

### The slide

- **R35.** The panel moves in from beyond its edge, by its own width or height, in `DURATION_OF_SLIDING_IN`. It slows down towards the end.
- **R36.** It moves out in `DURATION_OF_SLIDING_OUT`, speeding up.
- **R37.** While it moves, it can be clicked where it is drawn.
- **R38.** With "Reduce motion" on in macOS, it appears and disappears at once.
- **R39.** No mod runs its code because of a slide.

## The numbers

All in one place: a struct `FeelOfPanelsAtEdges` at the top of `src/layout/mouse_at_edges.rs`, with these as its `Default`. Nothing else in the code has a number about this. To tune it, change a value and run `./open-test-config.sh`.

| Name | Starts at | What it is |
|---|---|---|
| `DISTANCE_FROM_EDGE_INSIDE_WINDOW` | 8 px | How near the edge counts, inside the window |
| `DISTANCE_BEYOND_EDGE_THAT_COUNTS` | no limit | How far outside the window still counts |
| `SLACK_BESIDE_WINDOW` | 40 px | How far above or below the window still counts as level with it |
| `WAIT_BEFORE_SLIDING_IN` | 0 ms | How long the mouse must stay near the edge inside the window |
| `WAIT_BEFORE_SLIDING_OUT` | 300 ms | How long after the mouse has left |
| `DURATION_OF_SLIDING_IN` | 200 ms | |
| `DURATION_OF_SLIDING_OUT` | 160 ms | |
| `TIME_BETWEEN_LOOKS_AT_MOUSE_OUTSIDE_WINDOW` | 33 ms | How often the position is asked for while the mouse is outside |
| `SIZE_OF_SHADOW` | 24 px | |

They are a struct and not loose constants, so that tests can pass their own, and so that they can move to `settings.json` later without changing the rules.

## What macOS gives us

**Nothing new is needed, and no permission.** GPUI 0.3.16 already wraps what we use. Read in `gpui-pre-macos-0.3.16/src/window.rs` and `events.rs`:

- **Moves inside the window, and the moment the mouse leaves it.** GPUI puts an `NSTrackingArea` on the window's view, for moves, entering and leaving, also while another app is in front. We get `MouseMoveEvent` and `MouseExitEvent`.
- **Where the mouse is now, anywhere on screen.** `window.mouse_position()` asks `mouseLocationOutsideOfEventStream`. It is measured from the window, so it is negative left of it.

Not used: `NSEvent.addGlobalMonitorForEvents` (the fallback if asking is too slow), an invisible window beside ours (it would take clicks meant for what is behind it), and `CGEventTap` (macOS can ask the user to allow it).

## How to build it

Everything is in the layout box, except the docs and the test config.

### Step 1. Try the two unknowns

In a throwaway copy of the app, log what GPUI reports. See [Unknowns](#unknowns) 1 and 2. If either fails, the rules stay the same and only step 5 changes.

### Step 2. The setting and the edge

In `src/layout/layout_file.rs`:

- Read `autoShowOnHoverIfHidden` into the entry, `false` by default.
- Add `enum EdgeOfWindow { Left, Right, Top, Bottom }`.
- Add `LayoutTree::find_edge_that_a_panel_touches(entry) -> Option<EdgeOfWindow>`, by R2.
- Add `LayoutTree::find_hidden_panels_that_show_at_edges() -> Vec<(EntryIndex, EdgeOfWindow)>`, by R1 and R4. Only panels that are hidden now.
- Report the problem of R3 where the other problems of the layout are reported.

Tests: unit tests of the edge, for nested rows and columns, hidden neighbours and the middle.

### Step 3. The rules, without GPUI

A new file, `src/layout/mouse_at_edges.rs`. It knows nothing about panels, views or GPUI's window.

```rust
pub struct FeelOfPanelsAtEdges { /* the numbers above */ }

pub struct WhatIsKnownAboutTheMouse {
    pub position_from_window: Option<Point<Pixels>>, // None if unknown
    pub is_inside_window: bool,
    pub is_button_held: bool,
    pub size_of_window: Size<Pixels>,
    pub is_app_in_front: bool,
    pub now: Instant,
}

pub struct PanelAtEdge { pub edge: EdgeOfWindow, pub length: Pixels, pub is_kept_open: bool }

pub enum WhatToDoWithPanelAtEdge { SlideIn, Stay, SlideOut, SlideOutAtOnce, Nothing }

impl WatcherOfMouseAtEdges {
    pub fn decide_what_to_do(&mut self, mouse: &WhatIsKnownAboutTheMouse,
        panel: &PanelAtEdge, feel: &FeelOfPanelsAtEdges) -> WhatToDoWithPanelAtEdge;
    /// When to ask again, if no event comes: for the waits of R12 and R27.
    pub fn find_when_to_look_again(&self) -> Option<Instant>;
}
```

- `is_kept_open` is R25 and R26, which the caller knows.
- The watcher keeps when R6 and "nothing holds it" began, and whether the mouse must leave first (R31a). The caller tells it about a hide by an action with `note_that_an_action_hid_the_panel()`.

Tests: every requirement from R6 to R12, R23, R24, R27, R28, R30 and R31a as a plain unit test with made-up positions and times. This is where most of the testing is.

### Step 4. The third state

In `WindowLayout` (`src/layout.rs`):

```rust
/// A hidden panel that is drawn over the pages at its edge.
struct PeekingPanel { entry: EntryIndex, edge: EdgeOfWindow, slide: SlideOfPeekingPanel }
enum SlideOfPeekingPanel { In { started: Instant, from: f32 }, Open, Out { started: Instant, from: f32 } }
```

- `peeking_panel: Option<PeekingPanel>`. `from` is how far out it was, 0 to 1, for R30.
- The tree's `hidden` stays `true` while it peeks. So `render_split` and `room_for_window_buttons` don't change for the docked layout.
- `show_docked_panel`, `hide_docked_panel` and `show_or_hide_docked_panel` follow R31 to R33. `set_layout` follows R34.
- `panels_on_screen` includes it, for R22.

### Step 5. Feed the rules

In `WindowLayout`:

- **Listen** for `MouseMoveEvent`, `MouseExitEvent`, `MouseDownEvent` and `MouseUpEvent` on the window, in the capture phase, where `render_side_button_listener` is. Only if `find_hidden_panels_that_show_at_edges` isn't empty.
- **On each**, call `decide_what_to_do` for each such panel and do what it says.
- **While the mouse is outside** and a panel peeks, a task asks `window.mouse_position()` every `TIME_BETWEEN_LOOKS_AT_MOUSE_OUTSIDE_WINDOW`. It ends when the mouse is back inside or nothing peeks. So nothing runs while nothing peeks.
- **For the waits**, a timer for `find_when_to_look_again`.
- **When the app goes to the background or comes to the front**, with `cx.observe_window_activation`, for R8, R10 and R28.

### Step 6. Draw it

In `render` of `WindowLayout`, after the entries and before `floating_panels`:

- A box placed absolutely at its edge, with the size of R14, moved out by the slide's share of that size.
- In it, `render_panel` with the same view as when docked, in `.occlude()`, with the line and the shadow.
- Give it the `Room` of `room_for_window_buttons` that it would have when docked: work that out for the entry as if it weren't hidden.
- A click on a page while it peeks is R29: the listener of step 5 sees a `MouseDownEvent` outside the panel.

### Step 7. The slide

- While it slides, ask for the next frame with `window.request_animation_frame()`, and work out the offset from `started`, the duration and the curve. `cx.reduce_motion()` gives R38, as in `src/styled_components_for_mods/rotating_icon.rs`.
- The panel's view is `.cached(…)`. Inferred: moving it draws it again each frame, without running its mod. That is R39. Measure one frame with the shipped list of tabs and 50 tabs. The target is under 4 ms in a release build.
- If it is slower: draw the panel once at its final place and slide a clip over it instead. Decide after measuring.

### Step 8. Docs for users' agents

- `schemas/layout.schema.json`: the setting, on entries.
- `src/mod_finder/index_for_agents.md` and `.claude/skills/change-mod-writing/SKILL.md`: one short section, "Show a hidden panel when the mouse is at its edge".
- `docs/architecture.html`: the layout box now reads the mouse of the window, and has the setting.
- `configs/default-modern/layout.json`: turn it on for `vertical-tabs`.
- `types/`: nothing. No function is added.

### Step 9. The checklist and its test

- `test-config/configs/checklist/layout.json`: turn it on for a panel at the left edge.
- A checklist step: "Hide the panel, then move the mouse to the left side of the window. It slides in over the page. Move away, and it slides out."
- One test in `src/connect_boxes/tests_of_test_config.rs` that does that step with made-up mouse events, in the window that the other steps already use. It checks R6, R15, R27 and R33.
- The real mouse outside a real window is tried by hand. It isn't worth opening the real browser for.

### Step 10. Animate showing and hiding a docked panel

For `showPanel`, `hidePanel` and `showOrHidePanel` on every docked panel that touches an edge, whether or not it has the setting. Build it last, after peeking feels right. Leave it out if it needs much more than what is below.

**This is the only place where the page changes size**, because Cmd+S docks or undocks the panel. Peeking never does: R15.

**First choice: the page's width follows the slide.** The panel's space in its row grows or shrinks each frame, and the page beside it resizes with it.

- Dragging the line between panel and page already resizes the page live, so the drawing is there. Only the size comes from a clock instead of the mouse.
- The panels keep up: 92 to 111 frames a second while resizing (`docs/research/live-resize-test.md`).
- The page may not. It drew 56 new sizes a second on the New York Times, 39 on YouTube and 12 on a very long GitHub file. Where it is behind, the gap has the theme's colour, as while dragging.
- Try it on those three pages. Keep it if the slide looks smooth on the first two.

**Otherwise: the panel slides over the page, and the page changes size once.**

- **Coming in:** the panel slides in over the page, as when it peeks. The page gets narrower when the slide ends.
- **Going out:** the page gets wider when the slide starts, under the panel. Then the panel slides out over it.
- So the page is never narrower than what is free, and no gap shows.
- If that one resize makes the slide stutter, do it one frame before the slide starts, or one after it ends.

**In both:**

- Without the setting, the panel only uses the slide. It never opens because of the mouse.
- A panel that touches no edge hides and shows at once, as today.
- "Reduce motion" hides and shows at once.

## What crosses between boxes

- **`layout.json` gets one setting**, `autoShowOnHoverIfHidden`. Read by the layout box, written by users and their agents.
- **`WindowLayout::panels_on_screen` includes a peeking panel.** The actions box already calls it.
- **The three actions for docked panels keep their names and what they take.** What they do to a peeking panel is new: R31 to R33.

Nothing else. No WebKit type, no new event for mods, and no new action.

## Unknowns

1. **Do moves over a web page reach GPUI?** The tracking area should deliver them whatever is under the mouse, but the page is a separate WebKit view. If not: ask `window.mouse_position()` on a timer while a panel with the setting is hidden and the app is in front.
2. **Where does `MouseExitEvent` say the mouse was after a fast flick?** If it is the last place inside, ask `window.mouse_position()` once on that event.
3. **What does one frame of the slide cost** with a full list of tabs? See step 7.
4. **Does a tooltip or menu of a mod count as "in the panel"** for R26, or can the layout box not see it? If not, the mod runtime must say so, which is a change between boxes.
5. **Does the room for the window's buttons work** for a panel that isn't in the docked layout? See step 6.
6. **What Arc does exactly.** Each answer changes one number or rule:
   - How far beyond a small window can the mouse go before the sidebar hides? `DISTANCE_BEYOND_EDGE_THAT_COUNTS`
   - Does it stay when the mouse is beside the window but above or below it? `SLACK_BESIDE_WINDOW`
   - Does moving in from the left, on the way to the page, open it? Is there a wait? `WAIT_BEFORE_SLIDING_IN`
   - How long after the mouse leaves does it hide? `WAIT_BEFORE_SLIDING_OUT`
   - Does it open while a button is held, or while Arc is behind another app? R9 and R10
   - When Cmd+S hides it, does the page resize during the slide or after? Step 10

## Questions

Answered on 16 December 2026:

- **The name** is `autoShowOnHoverIfHidden`.
- **A docked panel that touches no edge** isn't animated. That is fine.
- **Cmd+S with the mouse over the panel** hides it straight away: R31a.
- **Peeking never changes the page's size.** Only Cmd+S does: R15 and step 10.

- **The page's width with Cmd+S:** it follows the slide if that is smooth. Otherwise it changes once: at the end when the panel comes in, at the start when it goes out. See step 10.

Nothing is open.
