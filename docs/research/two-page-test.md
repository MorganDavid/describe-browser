# Two pages side by side: what works, and what we chose

Date: 12 December 2026. Part 1 of [stage 5](../10-mvp.md#part-1-the-two-page-test-s). The test code was thrown away.

## Short answer

| Question | Answer | How we know |
|---|---|---|
| Is dragging the line between two live pages smooth? | **No.** Heavy pages fall behind and stutter | Measured |
| Does a strip show at the edges? | **Yes**, black, up to about 50 pixels wide | Seen in screenshots |
| Is a drop preview drawn above a page? | **Yes** | Seen in a screenshot |
| Does a drag keep working over a page? | **Yes** | Measured |
| Does a page stay loaded when it moves? | **Yes**, with its video playing and its typed text | Measured |
| Can `DockArea` follow our own layout? | **Not well.** We write our own | Read in source |

**Decisions**

1. **Resize on release.** While you drag, only the line moves. The pages resize once, when you let go. *Replaced on 15 December 2026: everything resizes live. See [the new test](live-resize-test.md).*
2. **Write our own layout.** Don't use `DockArea`, or gpui-base's resizable panels.

## What nobody has seen

- **How dragging feels by hand.** Every drag here was made by a program. The screenshots are single moments, not video.
- **The moment of release.** The source says to expect a black strip for a frame or two, as below. No screenshot caught one.

## How it was measured

A small release build with two live `WKWebView`s from our own web engine, each in a GPUI `NativeView`, with an 8-pixel line between them. Window: 1300 × 800. Mac: Apple M6, macOS 27.2.1.

| Run | Left page | Right page | Screen |
|---|---|---|---|
| A | YouTube, playing a video | The Verge | Locked |
| B | A very long source file on GitHub | The New York Times | Locked |
| C | YouTube, playing a video | The New York Times | On |

The drag moved the line 260 pixels each way, for 4 seconds in A and B and 12 seconds in C. The moves were mouse events put in the app's own queue, so they passed through AppKit and GPUI like real ones.

Run C is the one to trust. A and B happened while the Mac was locked. macOS then counts the window as hidden, so GPUI stops drawing and WebKit slows pages down. We made the app draw by asking its view for a frame every 16 ms.

### Dragging the line, with the screen on (run C)

"Behind" is the time from when the app drew a new width until the page heard of it. "Between frames" is measured inside the page.

| | Behind, typical | Behind, worst | Between frames, slowest 5% | Between frames, worst |
|---|---|---|---|---|
| YouTube, resizing live | 11 ms | 43 ms | 29 ms | 80 ms |
| The New York Times, resizing live | 7 ms | 165 ms | **132 ms** | **269 ms** |
| Either page, resizing on release | not resized | not resized | 18 ms | 19 ms |
| Either page, with no drag | not resized | not resized | 18 ms | 18 to 19 ms |

- The New York Times went more than 100 ms without a size change 38 times in 12 seconds.
- Of four screenshots during the live drag, all showed a black strip, beside the line or at the window's edge. The widest was about 50 pixels.
- Resizing on release, the pages ran as if nothing was happening. The app itself drew every 8.3 ms, with 95% of frames within 8.6 ms.

### The same with the screen locked (runs A and B)

Pages did worse. The New York Times fell up to 739 ms behind, and once kept one size for 2.2 seconds. Resizing on release caused no size changes during the drag here either.

### Dragging over a page

A drag from a handle above the pages went back and forth over both. The app heard every move but one or two, such as 474 of 475 in run C. The first is lost because GPUI uses it to tell a drag from a click. The drop preview was on the correct side, above the page and its video.

Once the button is down on our own content, AppKit sends the rest of the drag to us, even over a page.

**One trap.** GPUI's `on_mouse_up` and `capture_any_mouse_up` run only if the pointer is over that element, and a page blocks whatever is behind it. The test missed a release over a page this way, and its line stayed on screen. Listen on the window instead, with `window.on_mouse_event`.

### Moving a page

We swapped the pages, put them above each other inside a different element, then put them back, in all three runs. After each move, for every page:

- the page reported the new position and size, and heard of only **one** size change;
- `performance.timeOrigin` was the same, so it had not reloaded;
- the text in its field was still there;
- YouTube's video was still playing, and its time had moved on.

This works because a `NativeView` stays attached to the window. Only its frame changes.

## Read in source, not run

Versions: gpui-pre 0.3.16 and gpui-base 0.13.0.

### The strip

`gpui-pre-macos/src/window/native_views.rs`, at `update_background`: a page's new frame reaches the screen "a frame or two before" the drawing that goes with it. The gap shows the window's background. That is black unless someone calls `NativeView::set_background`. Resizing on release makes this happen once, not all through the drag. If a flash is visible then, give it the page's own colour.

### `DockArea`

`gpui-base/src/dock/`:

- **It owns its layout.** A drop changes its own tree, then it says `LayoutChanged`. We can't refuse or adjust the drop first. We would have to read its tree back and turn it into ours.
- **The middle means tabs.** `split_placement_at` fixes the middle at 35% to 65% of a pane, where a drop joins a tab group. We want the outer quarter to split and the middle to swap.
- **It resizes live**, because it uses gpui-base's resizable panels. There is no choice to resize on release.
- **It simplifies its tree.** A split with one child, or inside another split in the same direction, is merged away. Its tree would stop matching the file.

There is a way round some of this. It can be locked and given a new layout after every change, or used only for drags that we handle. But then it does little more than draw splits, and it would still resize live.

`h_resizable` and `v_resizable` also resize live and keep sizes of their own. That makes two owners for one fact.
