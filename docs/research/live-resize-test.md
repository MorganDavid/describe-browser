# Resizing live while you drag a line

Date: 15 December 2026. This replaces the first decision of [the two-page test](two-page-test.md): panes and pages now resize while you drag, not when you let go. The test code isn't in main. It is in a local worktree, `.claude/worktrees/perf-resize`, uncommitted.

## How it was measured

- A release build with the shipped layout, on an M4 MacBook Pro with the screen on.
- A program dragged the line between the list of tabs and the page. It moved 250 pixels right and 150 left, every 8 ms, for 7.5 seconds.
- The app recorded each frame that it drew.
- A script in the page recorded each `requestAnimationFrame`, and each `resize` with the frame after it. That frame is when the page had drawn its new size. WebKit runs `requestAnimationFrame` at most 60 times a second.
- Each case ran once.

## The window, with the panels and the line

In every mode, on every page, the app drew 92 to 111 frames a second, with at most 2.5 ms of work in its slowest 5% of frames. Resizing panels live costs nothing.

## The page, resizing live

- **The New York Times**
  - 56 fps on average, with 99% of frames within 34 ms.
  - 3 stalls of about 200 ms.
  - It drew a new size 55 times a second.
  - It was 5 px behind the pointer, typically, and 24 px in its slowest 5%.
- **YouTube, playing a video**
  - 39 fps on average, with 88% of frames within 34 ms. The slowest second had 35 frames.
  - It drew a new size 39 times a second.
  - It was 13 px behind, typically, and 28 px in its slowest 5%.
- **A very long file on GitHub** (Linux's `MAINTAINERS`)
  - 12 fps on average, with no frame within 34 ms.
  - It drew a new size 12 times a second.
  - It was 35 px behind, typically, and 107 px in its slowest 5%.
  - One layout of this page takes about 250 ms, also when it resizes only once.

## What else was tried

- **Resizing the page on release.** The page stays at 60 fps, but only a line moves.
- **Keeping the page's size and cropping it until you let go.** The page stays at 60 fps, but the crop or the strip beside it is 97 px typically and up to 250 px.
- **Giving the page its new size every 100 ms.** It was no smoother than live on YouTube, and worse on GitHub, at 24 fps in its slowest second.

## What we chose

- **Everything resizes live**, pages too, like in Chrome. Ordinary pages keep up. A heavy page draws its new size less often, while the panels stay fast.
- **The window's background is the theme's** (`NativeView::set_background`), so the strip beside a page that is behind isn't black.
- **A drag that is cancelled changes nothing.** Sizes go back to what they were.

A slower Mac hasn't been measured.
