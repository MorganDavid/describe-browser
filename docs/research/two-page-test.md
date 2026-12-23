# Two pages side by side: what works, and what we chose

Date: 12 December 2026. Part 1 of [stage 5](../10-mvp.md#part-1-the-two-page-test-s). The test code was thrown away.

## Short answer

| Question | Answer | How we know |
|---|---|---|
| Is dragging the line between two live pages smooth? | **No, so we don't do it.** Heavy pages fall behind, by up to 0.7 seconds | Measured, with the screen locked |
| Does a strip show at the edges? | **Expect one**, for a frame or two, in black | Read in source. Nobody has seen it |
| Is a drop preview drawn above a page? | **It should be.** It is ordinary GPUI content, like the menu from stage 2 | Read in source. Nobody has seen it |
| Does a drag keep working over a page? | **Yes** | Measured |
| Does a page stay loaded when it moves? | **Yes**, with its video playing and its typed text | Measured |
| Can `DockArea` follow our own layout? | **Not well.** We write our own | Read in source |

**Decisions**

1. **Resize on release.** While you drag, only the line moves. The pages resize once, when you let go.
2. **Write our own layout.** Don't use `DockArea`, or gpui-base's resizable panels.

## Not checked by eye

**The screen was locked during the whole test, so nobody has looked at it.** This matters:

- macOS says a window on a locked screen is hidden. GPUI then stops drawing, and WebKit slows pages down.
- We made the app draw by asking its view for a frame about every 16 ms. The drawing, the layout and the input were real. The screen was not.
- The numbers show how far pages fall behind, but **not what it looks like**. With the screen on, pages may do better.
- Moves and releases were mouse events put in the app's own queue. They pass through AppKit and GPUI like real ones. No hand moved a mouse.

Still to look at: the strip, the drop preview, and how the line feels to drag.

## How it was measured

A small release build with two live `WKWebView`s from our own web engine, each in a GPUI `NativeView`, with an 8-pixel line between them. Window: 1300 × 800. Mac: Apple M6, macOS 27.2.1.

| Run | Left page | Right page |
|---|---|---|
| A | YouTube, playing a video | The Verge, about 5,100 elements |
| B | A very long source file on GitHub | The New York Times, about 5,000 elements |

Each drag lasted 4 seconds and moved the line 260 pixels each way. Each page recorded its own size changes. "Behind" is the time from when the app drew a new width until the page heard of it.

### Dragging the line

While resizing live, from two drags per run:

| Page | Size changes in 4 s | Behind, typical | Behind, worst | Longest time with no change |
|---|---|---|---|---|
| YouTube | 55 to 93 | 8 to 29 ms | 76 ms | 268 ms |
| The Verge | 48 to 71 | 10 to 14 ms | 115 ms | 439 ms |
| GitHub | 68 to 74 | 7 to 10 ms | 151 ms | 282 ms |
| The New York Times | 22 to 28 | 15 to 16 ms | **739 ms** | **2,158 ms** |

- In both drags, The New York Times still had the wrong width 0.3 seconds after release.
- The app itself kept up. It drew about every 18 ms, near the 16 ms we asked for. **The pages are the slow part.**

When resizing on release, each page changed size **0 times** during the drag, and the app drew every 16.7 ms.

This compares the two ways on one machine. Don't use it as a frame rate.

### Dragging over a page

A drag from a handle above the pages went back and forth over both. The app heard 366 to 374 of 368 to 375 moves: all but the first one or two, which GPUI uses to tell a drag from a click. The drop preview was on the correct side when the drag stopped.

Once the button is down on our own content, AppKit sends the rest of the drag to us, even over a page.

**One trap, from the source:** GPUI's `on_mouse_up` and `capture_any_mouse_up` run only if the pointer is over that element, and a page blocks whatever is behind it. So a release over a page can be missed. Listen on the window instead, with `window.on_mouse_event`.

### Moving a page

We swapped the pages, put them above each other inside a different element, then put them back. After each move, for every page:

- the page reported the new position and size, and heard of only **one** size change;
- `performance.timeOrigin` was the same, so it had not reloaded;
- the text in its field was still there;
- YouTube's video was still playing, and its time had moved on.

This works because a `NativeView` stays attached to the window. Only its frame changes.

## Read in source, not run

Versions: gpui-pre 0.3.16 and gpui-base 0.13.0.

### The strip

`gpui-pre-macos/src/window/native_views.rs`, at `update_background`: a page's new frame reaches the screen "a frame or two before" the drawing that goes with it. The gap shows the window's background. That is black unless someone calls `NativeView::set_background`. Resizing on release makes this happen once, not all through the drag. If the flash is visible, give it the page's own colour.

### `DockArea`

`gpui-base/src/dock/`:

- **It owns its layout.** A drop changes its own tree, then it says `LayoutChanged`. We can't refuse or adjust the drop first. We would have to read its tree back and turn it into ours.
- **The middle means tabs.** `split_placement_at` fixes the middle at 35% to 65% of a pane, where a drop joins a tab group. We want the outer quarter to split and the middle to swap.
- **It resizes live**, because it uses gpui-base's resizable panels. There is no choice to resize on release.
- **It simplifies its tree.** A split with one child, or inside another split in the same direction, is merged away. Its tree would stop matching the file.

There is a way round some of this. It can be locked and given a new layout after every change, or used only for drags that we handle. But then it does little more than draw splits, and the first, second and third points still get in the way.

`h_resizable` and `v_resizable` also resize live and keep sizes of their own. That makes two owners for one fact.

Nothing here stops us using `DockArea` for something else later.
