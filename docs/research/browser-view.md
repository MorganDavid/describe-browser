# Browser view: WKWebView inside GPUI

Research date: 2026-12-12. Machine: macOS 27.2.1, Command Line Tools only (no Xcode), SDK 27.2.
Nothing was built or run. Everything below comes from reading source, SDK headers and web pages.

Labels: **[V]** verified in source or headers cited. **[I]** inference. **[R]** recommendation. **[?]** could not verify.

## Where the references point

| Short name | Location |
|---|---|
| `NV-mac` | `/private/tmp/claude-501/s/356990116665/scratchpad/src/herdr-app/vendor/gpui-pre-macos/src/window/native_views.rs` |
| `win-mac` | `.../herdr-app/vendor/gpui-pre-macos/src/window.rs` |
| `plat-mac` | `.../herdr-app/vendor/gpui-pre-macos/src/platform.rs` |
| `NV` | `.../herdr-app/vendor/gpui-pre/src/window/native_view.rs` |
| `scene` | `.../herdr-app/vendor/gpui-pre/src/scene.rs` |
| `metal` | `.../herdr-app/vendor/gpui-pre-apple/src/metal_renderer.rs` |
| `shaders` | `.../herdr-app/vendor/gpui-pre-apple/src/shaders.metal` |
| `example` | `.../herdr-app/vendor/gpui-pre/examples/native_view.rs` |
| `kit-web` | `.../src/gpui-kit/crates/webview/src/` |
| `SDK` | `/Library/Developer/CommandLineTools/SDKs/MacOSX27.2.sdk/System/Library/Frameworks/WebKit.framework/Headers/` |
| `WK` | `https://github.com/WebKit/WebKit/blob/main/Source/WebKit/` (read at about `8da88c8155`, 2026-12-12; line numbers will drift) |

WebKit `main` is newer than the WebKit shipped in macOS 27.2. Treat `WK` findings as strong hints about the shipped framework and `SDK` findings as fact.

## Summary

1. **Option C already exists in GPUI.** [V] `gpui::NativeView` puts an `NSView` behind GPUI's Metal view, erases a hole in the scene where the element is, and routes mouse, keyboard and focus. Its shipped example is a live `WKWebView` with a GPUI palette over it. It merged into Zed on 2026-11-22 ([#67311](https://github.com/zed-industries/zed/pull/67311)) and is in our vendored `gpui-pre` 0.3.14.
2. **Use it as the default for all layering.** [R] Keep a child panel for UI that must leave the window, and snapshots for transitions only.
3. **WebKit gives us pages, not tabs.** [V] One `WKWebView` is one browsing context with its own history. Strips, order, groups, pinning, unloading and session files are ours.
4. **Main costs of option C:** a frame or two of lag when the page rectangle animates, holes that are always square-cornered, no blur of page pixels, no opacity or transforms on pages, and GPUI's accessibility tree hides the page.
5. **Largest product gaps versus Safari:** passkeys need an Apple-approved entitlement; tab mute and "is audible" are private API; web notifications have no public delegate; iCloud Keychain autofill for arbitrary sites and DRM are unverified.

## 1. Does WebKit provide tabs?

No. [V] The public headers have no tab object. `WKWebExtensionTab` and `WKWebExtensionWindow` are *protocols we implement* to tell extensions about our tabs (`SDK/WKWebExtensionTab.h`, `SDK/WKWebExtensionWindow.h`).

A `WKWebView` is an `NSView` plus one top-level browsing context: current document, back/forward list, scroll and form state, delegates and a configuration. Its process is not fixed: WebKit swaps web content processes across navigations (`WK/UIProcess/WebPageProxy.cpp`, `suspendCurrentPageIfPossible`, about line 1569).

| Need | WebKit gives us | We supply |
|---|---|---|
| Navigation | `loadRequest:`, `goBack`, `goForward`, `reload`, `reloadFromOrigin`, `stopLoading`; `WKNavigationDelegate` | Address parsing, search, error pages, policy |
| History in a tab | `backForwardList`, `goToBackForwardListItem:`. Read-only: no public way to insert entries | History menu, global history database |
| Live state | KVO-observable `title`, `URL`, `loading`, `estimatedProgress`, `canGoBack`, `canGoForward`, `hasOnlySecureContent`, `themeColor` (12.0), `fullscreenState` (13.0), camera and microphone state (12.0) | KVO observer object in Rust, coalesced into events |
| Session restore | `interactionState` (12.0): history, page, scroll, form data (`SDK/WKWebView.h:552-556`); session storage separately through `fetchDataOfTypes:`/`restoreData:` (26.0) | Persistence, versioning, fallback to plain URL |
| Popups | `createWebViewWithConfiguration:...` (`SDK/WKUIDelegate.h:97`), `webViewDidClose:` | New tab or window; popup blocking policy |
| Tabs, windows, pins, groups | Nothing | Everything |

Details that matter:

- **Popups.** [V] The returned view *must* be created with the configuration WebKit passes in, and WebKit loads the request itself. If the method is missing, the navigation is cancelled (`SDK/WKUIDelegate.h:85-97`). The answer is returned synchronously, so a JavaScript mod cannot be consulted asynchronously. [R] The core creates the view at once, then tells mods, which may place or close it.
- **Opener.** [V] WebKit carries the opener relationship inside that configuration. A related view must share the data store, or WebKit raises an Objective-C exception (`WK/UIProcess/API/Cocoa/WKWebView.mm`, about lines 655-661). [R] Never substitute our own configuration, and never move a tab between profiles: reopen the URL instead.
- **`interactionState` is opaque.** [V] It is typed `id`. Current source returns `NSData` and silently ignores other types (`WKWebView.mm`, about lines 1900-1915). [R] Store it with the OS version and always store URL and title beside it. Compatibility across macOS versions: **[?]**.
- **Hidden tabs.** [V] WebKit treats a view as not visible if it has no window, has a hidden ancestor, or its window is occluded (`WK/UIProcess/mac/PageClientImplMac.mm`, about lines 211-234). An unpainted `NativeView` is hidden through its container (`NV-mac:423+`), so background tabs report hidden. WebKit does not check whether another view covers it, so GPUI drawing on top does not throttle the page.
- **Suspended tabs.** [V] `WKPreferences.inactiveSchedulingPolicy` (14.0) offers suspend, throttle or none, but applies to views that are inactive **and detached from the view hierarchy**, and not while playing media or loading (`SDK/WKPreferences.h:89-99`). [I] A merely hidden `NativeView` is still attached, so the policy probably will not apply. Detach by dropping the `NativeView` handle while keeping the `WKWebView`.
- **Unloaded tabs.** [V] There is no public "discard" call. [R] Save `interactionState`, session storage and a small snapshot, then drop the view. Unsaved in-page state is lost, so exempt tabs with audio, capture, active downloads or edited forms.
- **Crashes.** [V] `webViewWebContentProcessDidTerminate:` reports them; we show the crash page and reload.

[R] Tab states: `Live(visible)`, `Live(hidden, attached)`, `Parked(view kept, detached)`, `Unloaded(state blob)`. Memory per state was not measured: **[?]**.

## 2. Embedding in a GPUI window

### What `gpui-kit/crates/webview` teaches

- [V] Without its "GPUI Fast" fork it adds the page as a plain child above GPUI. The README says the page then covers popovers and cannot be clipped by its container (README lines 27-28).
- [V] It has not adopted `NativeView`; its source and README do not mention it, though its lockfile pins `gpui-pre` 0.3.16.
- Lessons worth copying: round page sizes up to whole points because WebKit truncates (`kit-web/composition.rs:131-137`); forward Cut, Copy, Paste and Select All to the page (`macos.rs:183-192`, `lib.rs:464-479`); return first responder only if this page holds it (`macos.rs:168-181`); delay native teardown while the app is borrowed (`composition.rs:107-128`).
- [V] Its back and forward run `history.back()` in the page (`lib.rs:378-385`). We should call the native methods.

### What GPUI's `NativeView` does

View order inside the window's content view, back to front: container with page, then GPUI's Metal view (`NV-mac:258-293`, inserted `Below` the GPUI view).

| Topic | Behaviour | Evidence |
|---|---|---|
| Attach | `unsafe NativeView::new(NSView*, window, cx)`; retained until the last handle drops | `NV:102` |
| Placement | It is an element that fills its parent; frames are applied after each draw | `NV:162+`, `win-mac:2249-2260` |
| Clipping | Container has `clipsToBounds`; frame is bounds intersected with the content mask | `NV-mac:108-137`, `NV-mac:258+` |
| Drawing | Shader writes zero without blending, then later elements draw over it | `shaders:988-991`, `metal:352-358` |
| Opacity | The Metal layer is non-opaque only while a page is shown | `metal:468-474` |
| Mouse | GPUI's `hitTest:` returns nil where the page should get the event | `NV-mac:790-827`, `NV:313` |
| Keyboard | Page sees keys first; unused keys return to GPUI; `reserve_action` claims shortcuts | `NV-mac:1108+`, `NV-mac:1237+`, `NV:148`, `NV:326` |
| Focus | First responder follows GPUI focus; page scripts cannot steal it | `NV-mac:597-690` |
| Several pages | Supported, stacked in paint order | `NV-mac:373-420`, `NV-mac:526` |

Contract we must respect: [V] GPUI owns the view's frame, hidden flag, order and superview (`NV:97-101`). A view belongs to one window; moving to another means dropping the handle and making a new one (`NV:63-67`).

### Resizing and animation

- [V] The page's frame reaches the screen "a frame or two before" the GPUI scene that moves its hole, so an edge strip is briefly uncovered. GPUI fills it with the window background colour set through `set_background`, using one colour per window (`NV-mac:323-356`, `NV:123-130`). The author chose not to synchronise every frame because of cost.
- [V] GPUI presents in step with Core Animation only on layer display (which live window resize uses) and window activation (`win-mac:3543-3561`, `win-mac:3670-3691`).
- [I] Web content is drawn by another process and reflows on width changes, so it will also lag behind its own frame. Fixing GPUI's timing alone cannot remove that.
- [R] Do not animate page width every frame. Set the final size once and slide a GPUI panel over it, or animate a snapshot. For animated sidebars prefer overlaying, then one resize at the end.
- [V] A fix for content shaking during live window resize merged upstream on 2026-12-12 ([gpui #305](https://github.com/zed-industries/gpui/pull/305)); it is not in our vendored copy.

### Scroll, drag and focus

- [V] Scroll, gestures and cursors go natively to the page where no GPUI element blocks it.
- [V] **Version trap:** in 0.3.14 *any* hitbox above the page blocks it, even a hover-only one such as a scrollbar's. [#67686](https://github.com/zed-industries/zed/pull/67686) (2026-12-01) fixes this, so only `occlude` or `block_mouse_except_scroll` blocks, and an element can keep a press by stopping propagation. [I] By date, 0.3.16 (2026-12-07) is the first `gpui-pre` release with it. Use 0.3.16 or the new `zed-industries/gpui` repository.
- [V] Elements *behind* a page get no mouse moves over it, so a splitter drag needs `on_drag_move` or a temporary full-window element in front (`example:431-452`).
- [V] The page registers its own drag types (`WK/UIProcess/mac/WebViewImpl.mm`, about line 5101), while GPUI registers the *window* for file names only (`win-mac:1139-1143`). [I] File drops should reach the page. Drops onto a GPUI popover above a page may wrongly reach the page: **[?]**, test it.
- [V] Accessibility: the Zed authors state native views are missing from the window's accessibility tree because AccessKit replaces the content view's children ([#67316](https://github.com/zed-industries/zed/pull/67316)). This blocks proper VoiceOver use of pages and needs an upstream fix.

### Rounded corners

- [V] The erased hole is always a rectangle, and `NativeView` ignores element opacity and transforms (`NV:37-38`, `shaders:988-991`).
- [I] Rounding the page's own layer would reveal the window background in the corners, not the GPUI chrome.
- [R] First: paint a chrome-coloured ring over the page. With inner radius `r`, a ring at least `0.42 r` thick covers the square corners. It works only on solid chrome.
- [R] Later, for gradients or translucent chrome: a small upstream patch that adds corner radii to `PaintNativeView` and erases a rounded shape.

### A host view between GPUI and the page

[V] Two WebKit features move or resize the page view themselves:

- **Element fullscreen** swaps the page for a placeholder and moves it to a fullscreen window (`SDK/WKWebView.h:634-642`; `WK/UIProcess/mac/WKFullScreenWindowController.mm`, about lines 411-427).
- **Docked Web Inspector** adds a sibling in the page's superview and sets the page's frame (`WK/UIProcess/Inspector/mac/WebInspectorUIProxyMac.mm`, about lines 1245-1367).

Both conflict with GPUI's contract: a layout change during fullscreen would call `setFrame` on a page that is in another window (`NV-mac:423+`).

[R] Give GPUI our own plain `PageHostView` and put the `WKWebView` inside it with autoresizing. WebKit can then rearrange things inside a view we own. Cost: GPUI makes the *attached* view first responder (`NV-mac:687-715`), so the host must pass focus to the page. The safe way to do that without fighting GPUI's reconciliation is **[?]** and belongs in the first prototype. The fallback is a small patch to name a separate focus target.

## 3. Layering options

| Option | Works in this source? | Good | Bad |
|---|---|---|---|
| **C. Page behind GPUI** | Yes, built in | One scene, one focus model, normal `deferred`/`anchored` UI, shadows and translucency over pages, several pages | Lag on animated bounds; square holes; no blur of page; must stay inside the window |
| **A. Popup window or child panel** | Partly | Can leave the window; safe over any native view | Extra window per menu; focus, positioning and dismissal are ours |
| **B. Second GPUI surface above** | No | Same look as C | Needs a fork of window, renderer and input |
| **D. Snapshot while menus are open** | Yes, with public API | Allows blur, scaling, animation | Page freezes; async capture; flash risk |

### C in detail (recommended)

- [V] Feasibility is settled by shipped code, not theory: see the table above, unit tests in `NV` and `NV-mac`, and an example that opens a palette across the page edge (`example:255-303`).
- [V] The Zed authors report using it for browser tabs in their own app on macOS 26, with typing, shortcuts, splits, zoom, dialogs over the page and tab hiding exercised by hand ([#67311](https://github.com/zed-industries/zed/pull/67311)). The follow-up fixes were tested less ("not yet run in an app with a real `WKWebView`", #67316).
- [V] Dismiss-on-outside-click works: GPUI is told of the press before the page (`NV-mac:834-935`), and the example uses `on_mouse_down_out`.
- [I] Popovers must call `occlude()`; otherwise clicks fall through to the page. Our renderer should do this automatically for every mod-drawn menu, popover and dialog.
- [V] No backdrop-filter style was found in `gpui-pre/src/style.rs` or `styled.rs`. [I] GPUI cannot sample page pixels, so frosted menus over pages need a native effect view or a snapshot.
- [I] While a page shows, the window loses direct-to-display presentation, so there is some extra compositing cost. Not measured: **[?]**.
- [V] The whole feature is macOS-only today; other platforms return an error (`NV:88-91`).
- WebKit's own menus, `<select>` lists and context menus are native windows or `NSMenu`s, so they should appear above our UI as expected. [I]

### A in detail (second, for UI that leaves the window)

- [V] `WindowKind::AnchoredPopup`, the kind meant for menus, is **rejected on macOS** (`plat-mac:758-762`).
- [V] `WindowKind::PopUp` is a non-activating `NSPanel` at level 101 that joins all Spaces (`win-mac:1086-1089`, `win-mac:1351-1361`). It is not attached to a parent; `addChildWindow` does not appear in `window.rs`. [I] It will float above other apps and will not follow a moved window, so it needs a patch or our own AppKit code.
- [R] Use it for tooltips or menus larger than the window, and for detached panels. Attach it with `addChildWindow:ordered:`.

### B in detail (avoid)

[V] Each GPUI window builds exactly one `GPUIView` with one renderer (`win-mac:1149-1153`, `win-mac:1318-1320`). [I] A second surface would need scene splitting, a second drawable and event routing, and would deliver nothing C does not.

### D in detail (tool, not a strategy)

`takeSnapshotWithConfiguration:` is public and asynchronous. [R] Use it for tab previews, page resize animation, tab-switch placeholders and blurred backdrops. Do not use it for ordinary menus, since video and live pages would visibly freeze.

### Recommended order

1. **C** through upstream `NativeView`, on a version with #67686.
2. **C plus small upstream patches**: rounded holes, focus target, optional transaction-synchronised presentation while resizing.
3. **A** as a child panel, only for UI that must cross the window edge.
4. **D** for transitions and effects.
5. **B** not at all.

## 4. Feature coverage

"From" is the macOS version in the 27.2 SDK headers unless stated. Private means an underscore API in WebKit source: usable outside the App Store at our own risk, and liable to change.

| Feature | Public API | From | Gap versus Safari |
|---|---|---|---|
| Profiles | `WKWebsiteDataStore dataStoreForIdentifier:`, `removeDataStoreForIdentifier:` | 14.0 | All views must be released before removal. Good fit |
| Private browsing | `nonPersistentDataStore` | 10.11 [?] | Share one instance per private window. Safari's extra tracking protections: [?] |
| Cookies | `WKHTTPCookieStore` get/set/delete/observe; policy 14.0; bulk set 26.0; per-URL get 27.0 | 10.13 | No per-site rules beyond global policy |
| Data transfer | `WKWebsiteDataStore fetchDataOfTypes:`/`restoreData:` | 26.0 | Opaque blob |
| Downloads | `WKDownload`, `WKDownloadDelegate`, `startDownloadUsingRequest:`, `resumeDownloadFromResumeData:` | 11.3 | List, progress UI, quarantine and safety checks are ours |
| Camera, microphone | `requestMediaCapturePermissionForOrigin:...`; capture state and mute | 12.0 | Also needs Info.plist text and entitlements. No remembered decisions |
| Screen capture | No public delegate found | - | Private only [?] |
| Location | `requestGeolocationPermissionForOrigin:...` | **27.0** | Before 27.0 only private equivalents (`WKUIDelegatePrivate.h`, about 170) |
| Notifications | None | - | `_webView:requestNotificationPermission...` is private; without it requests are denied (`UIDelegate.mm`, about 864-875). Push defaults off. Actual display path: [?] |
| File upload | `runOpenPanelWithParameters:...` | 10.12 | Without it, upload acts as Cancel (`WKUIDelegate.h:291`) |
| JavaScript dialogs | alert, confirm, prompt delegate methods | 10.10 | We draw them. `beforeunload` confirmation is private (`WKUIDelegatePrivate.h`, about 173) |
| Find in page | `findString:withConfiguration:` | 11.0 | Returns match found or not; no count or highlight-all. Counts are private |
| Zoom | `pageZoom` 11.0; `magnification` | 10.10/11.0 | Per-site memory is ours |
| PDF | Pages display PDFs; `createPDFWithConfiguration:` exports | 11.0 | Safari's PDF toolbar parity: [?] |
| Printing | `printOperationWithPrintInfo:` | 11.0 | Page must run the operation on a window; details need testing |
| User scripts | `WKUserScript`, `addUserScript:`; content worlds | 11.0 for worlds | Removal is all-or-nothing |
| User styles | None public (`_WKUserStyleSheet` is private) | - | Inject a `<style>` element from a script; can flash, and page CSP effects need testing |
| Content blocking | `WKContentRuleListStore` compile/look up; add/remove lists | 10.13 | JSON rules, compiled; no request callback for blocking |
| Audio state | `requestMediaPlaybackStateWithCompletionHandler:`, `setAllMediaPlaybackSuspended:` | 12.0 | Not "is audible" |
| Tab mute | **None public** (`_setPageMuted:`, `_isPlayingAudio` private) | - | Script fallback misses Web Audio and frames |
| Favicons | None public (`_iconLoadingDelegate` private) | - | Read `<link rel=icon>` by script and fetch ourselves |
| Snapshots | `takeSnapshotWithConfiguration:` | 10.13 | Behaviour for hidden views: [?] |
| Fullscreen | `elementFullscreenEnabled` (default **off**), `fullscreenState` | 12.3, 13.0 | Moves the view; see section 2 |
| Picture in picture | None public on macOS (header marks it iOS-only) | - | Preference is private and defaults off on macOS in source |
| Inspector | `inspectable` | 13.3 | Opened from Safari's Develop menu. "Inspect Element" depends on the private developer-extras preference (`ContextMenuController.cpp`, about 269). No public "open inspector" |
| Extensions | `WKWebExtension`, `...Context`, `...Controller`, tab and window protocols | 15.4 | We implement tabs, windows, permission prompts and install flow. No store access. API coverage versus Safari: [?] |
| Passkeys | WebAuthn is on in WebKit; entitlement `com.apple.developer.web-browser.public-key-credential` | 13.3 | Apple approval required; see section 5 |
| Password autofill | `willSubmitForm:` and autofill-enabled content worlds help us build our own | 27.0 | iCloud Keychain fill for arbitrary sites: [?], developer reports conflict |
| DRM | Encrypted Media is enabled by default in source | - | FairPlay and major streaming services in third-party apps: [?] |
| HTTP auth, certificates | `didReceiveAuthenticationChallenge:`; `serverTrust`; `shouldAllowDeprecatedTLS:` 11.0 | 10.10 | All UI and exceptions are ours |
| Custom URL schemes | `setURLSchemeHandler:forURLScheme:` | 10.13 | Throws for schemes WebKit already handles, such as https, and for duplicates (`WKWebViewConfiguration.h:215-227`) |
| Phishing warning | `fraudulentWebsiteWarningEnabled` | 10.15 | Same backend as Safari: [?] |
| HTTPS upgrade | `preferredHTTPSNavigationPolicy` | 15.2 | - |
| Lockdown and hardening | `lockdownModeEnabled` 13.0; `securityRestrictionMode` 26.4 | - | - |
| Content under toolbars | `obscuredContentInsets` | 26.0 | Useful for translucent mod toolbars |

[V] `objc2-web-kit` 0.3.2 (2025-10-04) is the latest release. docs.rs lists `obscuredContentInsets`, `interactionState`, `setInspectable`, find, print and snapshots, but not macOS 27 additions such as `loadURL:` or the location delegate. [R] Declare those few selectors ourselves with `msg_send!` and `define_class!`.

[R] Minimum macOS: **14.0** for profiles. Gate extensions at 15.4 and location at 27.0.

## 5. Processes, security and signing

### Processes

- [V] Page content, networking and GPU work run in separate Apple-supplied processes. `WKProcessPool` no longer has any effect (deprecated in 12.0, `WKWebViewConfiguration.h`).
- [V] Site isolation for cross-origin frames is marked unstable and defaults off in source (`UnifiedWebPreferences.yaml`). [I] Assume cross-site frames may share a process with the page, unlike Chrome.
- [I] All WebKit calls must stay on the main thread with GPUI. A slow delegate answer stalls that page, so each decision needs a default and a timeout.
- [V] Several WebKit methods raise Objective-C exceptions on bad input (invalid scheme, mismatched data store). [R] Validate first and catch at the adapter edge, since an uncaught exception aborts a Rust process.

### Keeping page scripts and mods apart

Facts [V]: scripts and message handlers can be bound to a named `WKContentWorld` (11.0), which has separate JavaScript globals but shares the DOM (`SDK/WKContentWorld.h:57-76`). Handlers registered without a world are visible to the page. `WKScriptMessage` carries frame and origin information.

[R] Rules:

1. Mods never run inside pages. They run in our JavaScript engine and hold opaque page IDs, never native pointers.
2. Page scripts requested by mods go into one world per mod. Use the page world only with an explicit permission.
3. Register every handler with a world; never use the world-less `addScriptMessageHandler:name:`.
4. Treat every message as hostile. Check frame, origin and schema in Rust. The DOM is shared, so a page can feed lies to an isolated script.
5. Use `callAsyncJavaScript:arguments:` with arguments. Never build scripts by joining strings.
6. Expose no general "run in page" or cookie access by default. Make these per-mod, per-site permissions.
7. If a mod can draw above pages, it can imitate permission prompts and the address bar. Draw security prompts from the core in a region mods cannot cover.
8. Internal pages use a custom scheme with their own configuration, and web pages must not be able to navigate to privileged ones.
9. Keep `inspectable` off in release builds unless the user turns it on.

### Signing without Xcode

- [V] This machine has `codesign`, `notarytool` and `stapler` from the Command Line Tools, but no `metal` compiler and no signing identity.
- [V] GPUI's Metal shaders can be compiled at run time with the `runtime_shaders` feature (`gpui-pre-apple/build.rs`, `Cargo.toml.orig:24`); Herdr does this. So Xcode is not needed to build.
- [V] WebKit stores default data under `~/Library/WebKit/<bundle id>/WebsiteData`, or the *process name* when there is no bundle (`WebsiteDataStoreCocoa.mm`, about lines 122-131 and 592-607). [R] Run from a real `.app` with a fixed bundle ID even in development, or data will move when the binary is renamed.
- [I] An ad-hoc signature is enough for local page loading. Camera, microphone and location prompts need a bundle with usage strings, and ad-hoc signatures change on rebuild, so macOS may ask again. A stable self-signed or Apple Development identity avoids this.

| Need | Local | Distribution |
|---|---|---|
| Load pages | Ad-hoc `.app` [I] | Developer ID, hardened runtime, notarisation |
| Camera, microphone, location | Usage strings in Info.plist | Plus hardened-runtime entitlements (`device.camera`, `device.audio-input`, `personal-information.location`) |
| JIT for our mod engine | Not needed when unhardened [I] | `cs.allow-jit` if the engine uses JIT. WebKit's own JIT runs in Apple's process, so pages do not need it [I] |
| Default browser | `http` and `https` in Info.plist | Same. The `com.apple.developer.web-browser` entitlement is iOS-only [V] |
| Passkeys on any site | Not available with ad-hoc signing [I] | Managed entitlement plus provisioning profile |

**Passkeys.** [V] Apple's [entitlement page](https://developer.apple.com/documentation/bundleresources/entitlements/com.apple.developer.web-browser.public-key-credential) requires the Account Holder of an **organization's** developer account, a request form, and an app that acts as a real browser. A personal account therefore appears insufficient [I]. Developers report that approval made WebAuthn work in their app ([thread](https://developer.apple.com/forums/thread/774904)) and long waits ([thread](https://developer.apple.com/forums/thread/856866)). Apply early.

**App Store.** [I] Private selectors risk rejection, so plan for direct distribution. Put every private call behind one `private-webkit` feature with `respondsToSelector:` checks.

## 6. Proposed `WebEngine` adapter

[R] Three levels: engine, profile, page. The core owns tabs. Calls are main-thread only, results arrive as events, and decisions use tokens that resolve exactly once. Unsupported features are reported, not faked.

```rust
pub trait WebEngine {
    type Profile: WebProfile;
    fn capabilities(&self) -> EngineCapabilities;
    fn open_profile(&self, kind: ProfileKind) -> Result<Self::Profile>; // Persistent(Uuid) | Ephemeral
    fn delete_profile(&self, id: Uuid) -> Pending<()>;
}

pub trait WebProfile {
    type Page: WebPage;
    fn create_page(&self, options: PageOptions, events: EventSink) -> Result<Self::Page>;
    fn cookies(&self) -> &dyn CookieStore;
    fn clear_data(&self, kinds: DataKinds, since: Option<SystemTime>) -> Pending<()>;
    fn set_content_rules(&self, rules: ContentRules) -> Pending<()>;
}

pub trait WebPage {
    fn id(&self) -> PageId;
    fn state(&self) -> PageState; // url, title, loading, progress, can_go_back, security, theme colour

    fn load(&self, target: LoadTarget);
    fn go(&self, delta: i32);
    fn reload(&self, ignore_cache: bool);
    fn stop(&self);
    fn history(&self) -> Vec<HistoryEntry>;

    fn save_state(&self) -> Pending<PageStateBlob>; // tagged with engine and version
    fn restore_state(&self, blob: PageStateBlob) -> Result<()>;
    fn set_lifecycle(&self, state: Lifecycle);      // Active | Hidden | Parked

    fn surface(&self) -> PageSurface;               // see below
    fn focus(&self, focused: bool);
    fn edit(&self, command: EditCommand);

    fn run_script(&self, script: ScriptCall) -> Pending<Json>; // world, frame, arguments
    fn add_user_script(&self, script: UserScript) -> ScriptId;
    fn remove_user_script(&self, id: ScriptId);

    fn find(&self, query: FindQuery) -> Pending<FindResult>;   // match count is optional
    fn set_zoom(&self, factor: f64);
    fn snapshot(&self, options: SnapshotOptions) -> Pending<Image>;
    fn print(&self);
    fn export_pdf(&self) -> Pending<Vec<u8>>;
    fn set_muted(&self, muted: bool) -> Result<(), Unsupported>;
    fn open_devtools(&self) -> Result<(), Unsupported>;
    fn close(&self);
}

pub enum PageSurface {
    NativeView(NonNull<c_void>), // macOS: the PageHostView, passed to gpui::NativeView
    SharedTexture(TextureSource), // for an off-screen engine later
}

pub enum PageEvent {
    StateChanged(PageStateDelta),       // coalesced
    NavigationStarted { .. }, NavigationCommitted { .. },
    NavigationFinished, NavigationFailed(LoadError),
    FaviconCandidates(Vec<IconLink>), MediaChanged(MediaState), FullscreenChanged(bool),
    ScriptMessage { world: WorldId, frame: FrameInfo, body: Json },
    PageOpened { page: PageId, opener: PageId, features: WindowFeatures }, // already created
    CloseRequested, ProcessCrashed,
    // Each carries a token with a safe default if it is dropped.
    NavigationPolicy(NavigationRequest, Decision<NavPolicy>),
    Permission(PermissionRequest, Decision<PermissionAnswer>),
    Dialog(DialogRequest, Decision<DialogAnswer>),
    FilePicker(FileRequest, Decision<Vec<PathBuf>>),
    Auth(AuthChallenge, Decision<AuthAnswer>),
    Download(DownloadRequest, Decision<DownloadTarget>),
}
```

Adapter notes:

- WebKit completion handlers must be called exactly once. The token's `Drop` supplies the safe answer (deny, cancel).
- `PageOpened` is a notification, not a question, because WebKit needs the new view synchronously.
- User-script removal is all-or-nothing in WebKit, so the adapter rebuilds the list.
- Navigation delegate, UI delegate, KVO observer and message handlers live in one retained object per page. Message handlers are held strongly, so use weak links back and remove them in `close()` to avoid cycles.

### What will not carry over to Chromium or CEF

The right-hand column is from general knowledge of CEF, not checked against current CEF source: **[?]**.

| Area | WebKit | Chromium/CEF |
|---|---|---|
| Surface | `NSView` hosted by `NativeView` | Own native view, or off-screen textures with input we forward |
| Profiles | UUID and Apple-chosen location | Directory paths and request contexts |
| State blob | `interactionState` | No equivalent; blobs never cross engines |
| Script worlds | Named content worlds and message handlers | Isolated worlds through renderer-side code and our own messaging |
| Blocking | Compiled rule lists | Per-request callbacks |
| Extensions | `WKWebExtension*` | Limited and differently shaped |
| Devtools | Safari or the docked inspector | Built-in window and remote protocol |
| Lifecycle | No discard; scheduling policy | Different throttling controls |
| Packaging | System framework | Large bundle, helper apps, separate signing, our own security updates |
| Passkeys, autofill, DRM | Apple frameworks and entitlements | Own implementation and licences |

[R] Keep WebKit types out of the trait, put engine-specific features behind `EngineCapabilities`, and do not promise mods that every engine supports everything.

## 7. First prototype: what to test

In order of risk. Each has a clear pass or fail.

1. `NativeView` on `gpui-pre` 0.3.16 or later with a direct `objc2-web-kit` page and a menu over it.
2. `PageHostView` focus: click in, type, open a menu, press Escape, return to the same field; Japanese input.
3. Video fullscreen in and out, including while the window layout changes and while the tab is closed.
4. Docked inspector, then resize the sidebar.
5. Sidebar drag and animated page width, filmed at 120 Hz; then the overlay and snapshot alternatives.
6. Two pages side by side: shortcuts, focus and background colour.
7. Park and re-show a tab: white flash, scroll position, audio, memory per state with 50 tabs.
8. Drag a file onto the page, and onto a popover above the page.
9. VoiceOver reaching the page.
10. FairPlay playback, password fill and web notifications from a signed `.app`.

## 8. Open unknowns

- Focus hand-off through a host view, and fullscreen behaviour under `NativeView`.
- Whether resize lag is acceptable without changing GPUI's presentation timing.
- Accessibility of pages until GPUI fixes its tree.
- Keychain autofill, FairPlay and notifications in a third-party app.
- `NativeView` API stability: it is three weeks old, and GPUI moved to its own repository on 2026-12-09.

## Sources

- GPUI: [#67311](https://github.com/zed-industries/zed/pull/67311), [#67316](https://github.com/zed-industries/zed/pull/67316), [#67686](https://github.com/zed-industries/zed/pull/67686), [gpui #305](https://github.com/zed-industries/gpui/pull/305), [zed-industries/gpui](https://github.com/zed-industries/gpui). An earlier separate attempt, [#62379](https://github.com/zed-industries/zed/pull/62379), closed unmerged.
- WebKit source: [PageClientImplMac.mm](https://github.com/WebKit/WebKit/blob/main/Source/WebKit/UIProcess/mac/PageClientImplMac.mm), [WKFullScreenWindowController.mm](https://github.com/WebKit/WebKit/blob/main/Source/WebKit/UIProcess/mac/WKFullScreenWindowController.mm), [WebInspectorUIProxyMac.mm](https://github.com/WebKit/WebKit/blob/main/Source/WebKit/UIProcess/Inspector/mac/WebInspectorUIProxyMac.mm), [WKWebViewPrivate.h](https://github.com/WebKit/WebKit/blob/main/Source/WebKit/UIProcess/API/Cocoa/WKWebViewPrivate.h), [WKUIDelegatePrivate.h](https://github.com/WebKit/WebKit/blob/main/Source/WebKit/UIProcess/API/Cocoa/WKUIDelegatePrivate.h), [UnifiedWebPreferences.yaml](https://github.com/WebKit/WebKit/blob/main/Source/WTF/Scripts/Preferences/UnifiedWebPreferences.yaml), [WebsiteDataStoreCocoa.mm](https://github.com/WebKit/WebKit/blob/main/Source/WebKit/UIProcess/WebsiteData/Cocoa/WebsiteDataStoreCocoa.mm)
- Rust bindings: [objc2-web-kit WKWebView](https://docs.rs/objc2-web-kit/latest/objc2_web_kit/struct.WKWebView.html), [WKUIDelegate](https://docs.rs/objc2-web-kit/latest/objc2_web_kit/trait.WKUIDelegate.html)
- Apple: [passkey entitlement](https://developer.apple.com/documentation/bundleresources/entitlements/com.apple.developer.web-browser.public-key-credential), [web-browser entitlement](https://developer.apple.com/documentation/bundleresources/entitlements/com.apple.developer.web-browser)
- Forum reports (anecdotal): [WebAuthn in WKWebView](https://developer.apple.com/forums/thread/774904), [passkey entitlement wait](https://developer.apple.com/forums/thread/856866), [autofill problems](https://developer.apple.com/forums/thread/772213)
