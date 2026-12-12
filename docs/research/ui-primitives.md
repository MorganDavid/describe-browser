# UI primitives: are they expressive enough, and what is missing?

Date: 12 December 2026. Read from source only; nothing was built, run or measured here.

- `gpui-kit` at `e4017e9` ("upstream"). Script layer: `gpui-kit/crates/shell` (gpui-shell 0.13).
- `herdr-app` at `3b155aa` ("Herdr"). Its `crates/herdr-shell` was forked from gpui-kit commit `1ccf011`; improvements are ported by behaviour, not merged (`herdr-app/crates/herdr-shell/README.md:5-13`).

Labels: **[V]** verified in source or docs. **[I]** inference from those facts. **[R]** recommendation. Performance figures are the projects' own documented numbers. `U:` is `gpui-kit/crates/shell/src/typings.rs`.

## Short answer

- [V] Inside ONE mod the toolkit is strong: flex/grid styling, native springs and transitions, retained nested views, virtual lists, overlays, resizable panes, text input, vector paths.
- [V] ACROSS mods it is weak. No mod can place another mod in its own tree, drag payloads are file paths only, and there is no second OS window.
- [I] So "everything is a mod" is not blocked by styling. It is blocked by composition (slots), the page element, drag-and-drop, and reorder/layout animation.
- [R] Start from upstream gpui-shell, not Herdr's fork, and port Herdr's few additions.

## 1. Inventory

### 1.1 What a script can use

| Area | Status | Evidence |
|---|---|---|
| div, text, svg, image by app path | both | U:2249-2268 |
| About 57 parametric styles plus 3,148 reflected no-argument styles | both | `gpui-kit/crates/shell/src/style.rs:92-` |
| hover / active / focus styles | both | U:2108-2112 |
| group + `group_hover` | upstream only | U:1909, U:2127 |
| Click, mouse down/up/move, key, wheel, pinch | both | U:1467-1588 |
| Window-wide move and release (works outside the element) | both | `on_window_mouse_move` U:1479, `on_window_mouse_up` U:1533 |
| Element size changes | both; size, not position | U:1967; `gpui-kit/crates/shell/src/materialize.rs:2500-2560` |
| Pointer position with element bounds in mouse events | both | U:1210 |
| Transition, spring, loop, frames, spin | both; five animatable properties | U:2037-2058, U:2217 |
| Drag and drop | **file paths only** | U:1552-1559; `materialize.rs:2570-2604` |
| Clipboard | both; text only | U:1087-1089 |
| Keyboard actions with context predicates | both | U:1040, U:1245, U:1598 |
| Virtual lists: `list`, `uniform_list`, `v_/h_virtual_list` | both | U:2333, U:2353, U:3233-3242 |
| Event handlers on virtual rows | upstream; Herdr's `v_virtual_list` allows one `on_item_click` | `herdr-app/crates/herdr-shell/src/materialize/components/virtual_list.rs:15-43` |
| Plain scroll handle (offset, content size, scroll to item) | Herdr only | `herdr-app/crates/herdr-shell/src/typings.rs:3118-3144` |
| Resizable panes, native drag | both; `on_resize` fires when the drag ends | U:1949-1958, U:2979-2998 |
| Popover, HoverCard, Popup, Select, Combobox, Slider, Textarea | both | U:3028-3428 |
| Text input: value, selection, change/submit/focus/blur events | both | U:3302-3339 |
| Text input: programmatic `focus()` / `blur()` | Herdr only | `herdr-app/crates/herdr-shell/src/typings.rs:3205-3210` |
| Dialog, sheet, toast | both, if the window root is a ShellRoot (1.3) | U:2474-2495 |
| Vector paths (`paint_path`) | both; static element, no draw loop, no text | U:2362-2376, U:2522 |
| Dock with tabs dragged between groups | both, in the typings | U:3701-3780 |
| Window drag area, start window move | upstream only | U:1815, U:2611 |
| Component catalog: Tree, Command, Menu, NativeMenuTrigger, TabBar, Sidebar, GridLayout, Editor, WebView and more | upstream only; Herdr passes an empty registry | `gpui-kit/crates/shell/Cargo.toml`; `gpui-kit/crates/shell/src/components/shell/` |

### 1.2 Absent

- [V] Typed or JSON drag payloads, drag-over/enter/leave callbacks, custom preview, end/cancel result. The preview is a fixed badge (`gpui-kit/crates/shell/src/drag_paths.rs:37-80`). The docs call general drag and drop deliberately unbound (`gpui-kit/docs/gpui-shell.md:4590`).
- [V] Animation of anything except opacity, width, height, left and top. No translate, scale, rotate, colour or blur; no "auto" height target, enter/exit, completion callback or layout animation. Only `spin` rotates, and that is for svg.
- [V] Opening another OS window. `open_window` is not bound (`gpui-kit/docs/gpui-shell.md:2645`, `4581`).
- [V] Images from bytes or an in-memory handle: `image(path)` takes an app path (U:2268).
- [V] Tooltips with content other than a string (U:1740). HoverCard covers rich content.
- [V] A canvas with a per-frame draw callback. "Script never enters layout or paint path" is a stated non-goal (`gpui-kit/docs/gpui-shell.md:182-212`).
- Not found by search: text measurement, an API to read an arbitrary element's window position, z-index, backdrop blur, unbinding keys. Absence of a match is weaker evidence than the items above.

### 1.3 Two traps

- [V] `ShellRoot::find` accepts only the window's first view, or the view directly inside a gpui-base Root (`gpui-kit/crates/shell/src/root.rs:329-343`). Herdr's window root is its own `AppWindow`, so it supplies `openOverlay` instead of the shell's dialogs and toasts.
- [V] Upstream `InputState` has no `focus()` in its typings (U:3302-3339). [I] "Open the palette and start typing" and inline rename need it. I did not find a confirmed workaround.

### 1.4 The existing WebView element (upstream)

- [V] State: `load_url`, `url`, `back`, `forward`, `reload`, `set_zoom`, `zoom`, `set_theme`, `evaluate_script` (returns nothing). Element: `on_load`, `on_message`. `http`/`https` only, gated by a network grant (`gpui-kit/crates/shell/src/components/shell/media/webview.rs:286-349`; `gpui-kit/docs/gpui-shell.md:2309-2356`).
- [V] `gpui-kit/examples/js_webview/main.js` is a small working example: address bar, back, forward, reload, title through `postMessage`.
- [V] Overlays draw above the page on macOS only with the GPUI Fast backend. Otherwise the native view covers popovers, dialogs and tooltips and cannot be partly clipped. If composition fails, it logs and falls back to that plain behaviour. The crate calls itself experimental (`gpui-kit/crates/webview/README.md`).
- [V] Not exposed to script: title, favicon, progress, can-go-back, new-window requests, downloads, snapshots, find, profiles, permission prompts. `show`, `hide`, `set_visible` and `focus` exist in Rust (`gpui-kit/crates/webview/src/lib.rs:312-368`) but are not bound.

## 2. The requests

"Today" means script only, on upstream unless noted, and within one mod. All verdicts are [I] from section 1; none was prototyped.

| | Request | Verdict | Missing primitive |
|---|---|---|---|
| a | Reorder tabs, others animate | Today for fixed-size tabs | Native reorder/layout animation, edge auto-scroll |
| b | Drag to another mod / out of window | **No** | Typed drag-and-drop, multi-window |
| c | Collapse with animation, hover-to-peek | Today if sidebar and page share a mod tree | Slot; page above/below overlay composition |
| d | Resizable sidebar | Today within one mod | Slot, to put other mods in the panes |
| e | Nested folders | Today | Animate to content height |
| f | Tabs shrink, then scroll | Today | None essential; plain ScrollHandle (port) |
| g | Star on unread, spacing | Today | Unread data from the core |
| h | Command palette | Nearly | Input `focus()`, overlays above the page |
| i | Right-click menu | Today on mod UI | Engine hook for menus on page content |
| j | 500 tabs | Probably; unmeasured | Animated reorder inside a virtual list |
| k | Split of two pages | Layout today | Full page element |
| l | Radial / mind map | Today, basic | Transforms, pan/zoom surface |
| m | Inline rename | Herdr yes; upstream nearly | Input `focus()` |
| n | Shortcuts, global and per mod | In-window today | Command/keymap registry, keys while a page has focus |
| o | Hover preview with thumbnail | Card today, picture no | Page snapshot, image from a handle |
| p | Themes | Today for tokens | Per-subtree look, window blur |

### Sketches and notes

**(a) Reorder.** Absolute tabs keyed by id; the dragged one follows the pointer, the rest spring:

```js
tabs.map((t, i) => {
  const dragging = t.id === this.drag?.id;
  const el = div().id(t.id).absolute().w(W).left(dragging ? this.drag.x : i * W);
  return dragging ? el : el.spring("left");
})
// container: on_window_mouse_move updates drag.x and the order, then cx.notify()
//            on_window_mouse_up commits; releasing outside the element is covered
```

Each pointer move costs a script render. Variable widths need the script to know every width. Herdr's own mods do less: `defaults/mods/tabs/main.js:96-107` reorders only on drop, and the spaces list shows a 2 px insertion line.

**(b) Cross-mod drag.** Both mods could watch window-wide pointer events and share state (`shared()`/`setShared` in Herdr), but there is no shared preview, no hit-testing contract and nothing beyond the window. This fakes a demo and is not a primitive.

**(c) Sidebar.** `div().w(open ? 240 : 0).overflow_hidden().transition("width", …)`. Peek: an absolute panel animating `left`, with `on_hover` and a timer. Herdr's cross-mod peek is Rust (`herdr-app/src/window/floats.rs:17-24`: 360 ms snap, 220 ms reveal, 280 ms leave). Animating page width means resizing a native web view every frame; cost unknown. Overlaying rather than pushing avoids it.

**(d) Resize.** `h_resizable("w").child(resizable_panel()…)`. The drag is native. No script call to set a pane's size was seen.

**(e) Folders.** Recursive rows. To animate, set height to `visibleRows * rowHeight`, or use the catalog Tree. For large trees flatten into a virtual list.

**(f) Shrink.** `on_size_change` gives the strip width; `w = clamp(min, strip / n, max)`, with a width transition, then horizontal scroll at the minimum.

**(g)** `.when(t.unread, e => e.child(star))` and a `gap` change.

**(h) Palette.** Herdr: `openOverlay({ kind: "dialog", mod, width })` (`herdr-app/defaults/herdr.d.ts:492`). Upstream: `window.open_dialog`, or the catalog Command.

**(i) Menu.** `on_mouse_down("right")` with Popover/Popup, or catalog NativeMenuTrigger for a real macOS menu.

**(j) 500 tabs.** `uniform_list` or `v_virtual_list`, so only visible rows are described. The row callback enters the VM as the list draws (`v_virtual_list`: twice per frame), so keep it small.

**(l) Radial.** Trigonometry for `left`/`top`, `paint_path` for links, springs for movement. No scale or rotation.

**(m) Rename.** Swap the label for an Input; `submit` commits, `blur` cancels or commits, `set_selected_range` selects all.

**(n) Keys.** `cx.bind_keys` with `key_context`. Herdr adds `keys.json` scopes and delivers `<mod>.<command>` through `nextCommand`, only to copies currently shown (`herdr-app/src/mods.rs:1017-1040`). [I] A focused WKWebView receives keys first, so browser shortcuts need core routing.

**(p) Themes.** `theme()` tokens and theme files in Herdr; `cx.theme()` upstream. Herdr's `window_blur` is a layout-root option, not a style mods can use (`herdr-app/src/layout.rs:595`).

## 3. How Herdr composes a window, and nesting

### Facts [V]

- A layout is a JSON tree of `block | row | column | stack` (`herdr-app/src/layout.rs:327-345`). A block's content is a terminal, a mod with props, a tab context or an agent (`layout.rs:16-35`). Sizes are pixels or weights (`layout.rs:85-92`). Floats have an edge, alignment and optional peek (`layout.rs:68-83`).
- Rust walks the tree: `render_node` (`herdr-app/src/window.rs:5286`), `render_block` (5369), `render_slot` (5453), native separators and dragging (5524, 5615), overlays (5681).
- Each placed mod is a separate copy with its own ShellRoot. All share one script runtime (`window.rs:2123-2155`).
- Overlay kinds are dialog, popup, toast and window, all drawn inside the one OS window (`window.rs:382-395`). An overlay can carry a whole layout tree of its own (`window.rs:4523`).
- Herdr tells mod authors they cannot "draw outside your block except through overlays" or "read or change other mods' code at run time" (`herdr-app/defaults/AGENTS.md:39-41`).

### Is nesting supported?

- **Within one mod: yes** [V]. `cx.new(ViewClass, props)` makes retained nested views (U:1116).
- **One mod containing another: no** [V]. Only the Rust layout places mods. The layout is data, not script, so the window itself is not a mod.
- **Feasible: yes** [I]. A Rust host module can export an element constructor to script: `HostModule::component(name, build)` returns any GPUI element (`gpui-kit/crates/shell/src/host_modules.rs:445-460`; tested in `crates/shell/src/tests/render.rs:58-128`). Herdr has the same hook but registers nothing. A core could return another mod's root view from it:

```js
Slot.new("sidebar", { mod: "vertical-tabs", props: { side: "left" } })
```

What that needs [I]:
1. The core owns mod copies and preloads them; loading cannot happen while a render is in progress.
2. Lifetime rules: what survives when a slot moves, hides or disappears.
3. A cycle guard across mods. Upstream already draws nothing for a view nested in itself and caps nesting at 65 levels (`gpui-kit/docs/gpui-shell.md:3419`); whether that covers separate ShellRoots was not checked.
4. A fallback box when the nested mod fails, so one bad mod does not blank the window.
5. A root overlay layer reachable from any depth (the trap in 1.3).

[R] With Slot, the window is an ordinary mod returning rows, resizable panes, Slots and Pages. A JSON layout then becomes one possible window mod, not a core concept. Keep a built-in safe window for when the window mod fails.

## 4. Rust or script?

### Documented evidence [V]

- Hover, focus, scroll and animation frames never run script. Script `render` runs only after `cx.notify()` or equivalent invalidation (`gpui-kit/docs/gpui-shell.md:995-1169`, `3466-3489`).
- A 443-node panel: about 1.4 ms script to snapshot, 0.7 ms to materialize; a cached repaint is 1.8 ms with no script render. After optimisation a Linux run gives 0.62 ms (`gpui-shell.md:3461-3746`). A 120 Hz frame is 8.3 ms.
- gpui-shell's own rule: where per-frame cost is inherent, including "a very long list, a drag interaction", use "a native component the script configures, not a faster script render" (`gpui-shell.md:3491-3493`).
- Herdr warns that every mod redraw redraws the whole window, and a 90 ms script timer costs real battery (`herdr-app/defaults/AGENTS.md:1307-1309`).
- Watchdogs stop a render after 2 s and an event after 5 s (`gpui-shell.md:3411-3427`).
- `herdr-app/scripts/bench.py` is a CPU and redraw harness. No stored results or targets were found.

### Split [I/R]

| Must be Rust | Fine in script |
|---|---|
| Drag preview, hit testing, auto-scroll | What can be dragged, what a drop does |
| Reorder/layout animation each frame | Order, and which spring to use |
| Scrolling, virtualisation, pane resizing | Row contents |
| Page composition, snapshots, key routing | Where pages go, what shortcuts do |
| Hover delays and peek motion | When to peek, what it contains |

A small tab strip rendered by script on every pointer move probably fits in a 120 Hz frame. I found no benchmark for it, nor for hundreds of tabs. All mods share one VM, so one slow mod stalls the others, which is the stronger argument for native drags.

## 5. Ranked primitives to add [R]

Sizes are judgement: S = days, M = one to three weeks, L = a month or more.

| # | Primitive | Unlocks | Size |
|---|---|---|---|
| 1 | **Slot**: mount any mod by name and props; lifetime, error fallback, cycle guard | "The window is a mod"; c, d, k | M-L |
| 2 | **Page element**: full state and events, focus/hide, overlays above it, key routing | Being a browser; h, k, n | L |
| 3 | **Typed drag and drop**: type + JSON, over/leave/drop with position, script-drawn preview, end result including outside the window | b | M |
| 4 | **Layout animation**: children animate when order or size changes, enter/exit, auto height | a, c, e, j | M-L |
| 5 | **Root overlay layer** for any nested mod: anchored to element, pointer or edge; modal or not | c, h, i, o | M |
| 6 | **Small ports**: input `focus()`/`blur()`, plain ScrollHandle, element bounds in window coordinates | f, h, m | S |
| 7 | **Command and keymap registry**: global and per-mod scope, conflicts, unbind, works while a page has focus | n | M |
| 8 | **Image handles**: page snapshot, favicon, image from bytes | o | S-M |
| 9 | **Multi-window**: open a window with a given mod, move a page between windows | tear-off half of b | L |
| 10 | **Transforms**: translate, scale, rotate, colour, completion callback | l, polish | M |
| 11 | **Look**: per-subtree tokens, window blur as a style | p | S |

Numbers 1 and 2 decide the architecture. Number 6 is the cheapest win. Numbers 3 and 4 should share one native drag session, so that a sortable list is configuration rather than a separate feature. None of these names a tab, a sidebar or a bookmark, so the core stays free of features.

## 6. Unknowns to settle with prototypes

1. GPUI Fast with many WKWebViews: overlay correctness, animated resizing, memory, fallback frequency. This is the largest risk.
2. Slot behaviour on hot reload, focus movement and nested overlays.
3. Real cost of a script render per pointer move with several mods on screen.
4. Keyboard and drag events when WKWebView owns the pointer or focus.
5. Whether one shared VM is acceptable, or slow mods need isolation.
6. Whether any upstream workaround focuses an Input from script.

Suggested first prototype: a window mod with two Slots (a tab list and a page), an animated peek sidebar above the page, and a palette that takes focus. It exercises 1, 2, 5 and 6 together.
