# 31. Ready for release: plan

Written on 18 December 2026. **Done:** the licence (step 8), crash reports and logs (step 3), the page when a page fails (step 4), and `prompt()` from step 5, all on 19 December 2026 except the licence. HTTP sign-in is left out for now.

**The goal: a stranger can download change-browse from describebrowser.com, open it without a warning from macOS, use it every day, install a newer version over it without losing anything, and send us a useful report when it crashes.**

Two larger parts have plans of their own:

- [Unloading idle tabs](32-unloading-idle-tabs-plan.md)
- [Security and isolation of mods](33-mod-security-and-isolation-plan.md)
- [Releases in CI](34-releases-in-ci-plan.md), which replaces "What the release script does" below

Later, and not in this plan: passkeys ([plan 29](29-passkeys-plan.md)), the final name and bundle ID, automatic updates, and older versions of macOS. GitHub already runs the unit tests (`.github/workflows/unit-tests.yml`).

In this document, **tested** means on this Mac, **read** means in Apple's documentation or someone's source, and **inferred** is my own reasoning.

## The steps

1. [Signing and notarising](#1-signing-and-notarising) (M)
2. [Installing a new version, and Check for Updates](#2-installing-a-new-version-and-check-for-updates) (S)
3. [Crash reports and logs](#3-crash-reports-and-logs) (M, done)
4. [A page when a page fails](#4-a-page-when-a-page-fails) (S, done)
5. [Sign-in dialogs and `prompt()`](#5-sign-in-dialogs-and-prompt) (M, `prompt()` done, sign-in not built)
6. [Clearing cookies and site data](#6-clearing-cookies-and-site-data) (S)
7. [VoiceOver](#7-voiceover) (M, or skip)
8. [Licence](#8-licence) (done)
9. [The bundle ID, later](#9-the-bundle-id-later)

## 1. Signing and notarising

### How it works

macOS checks every app that was downloaded from the internet before it opens the first time. This check is Gatekeeper. It wants two things:

- **A signature with a Developer ID.** This proves who made the app and that nobody changed it. Today `run.sh` signs "ad hoc", which proves nothing, so macOS says that the app "can't be opened" and only System Settings can override that.
- **Notarisation.** We upload the signed app to Apple. A machine scans it for malware, in a few minutes, and Apple remembers that it is fine. Nobody at Apple looks at it, and it isn't the App Store review. We then attach Apple's answer to the app ("stapling"), so the check works offline too.

**Your developer account can do both.** Developer ID is part of the 99 USD membership. The app stays outside the App Store, so private WebKit features stay allowed (read).

### What you do once

1. **Make a Developer ID Application certificate.** Only the account holder can. Either in Xcode (Settings → Accounts → Manage Certificates → + → Developer ID Application), or at developer.apple.com → Certificates, with a request made in Keychain Access → Certificate Assistant. It lands in your login keychain. Check with `security find-identity -v -p codesigning`, which today finds none (tested).
2. **Give `notarytool` a password.** Make an app-specific password at account.apple.com, then:
   `xcrun notarytool store-credentials change-browse-notary --apple-id <you> --team-id <TEAMID>`
   The tools are already installed with the command line tools (tested: `/Library/Developer/CommandLineTools/usr/bin/notarytool` and `stapler`). Full Xcode is not needed.
3. Keep the certificate safe. Export it with its private key to a `.p12` file in your password manager. Yours lasts until 17 January 2028 (tested). Apps signed before then keep working after it ends, because of the timestamp; only new releases need a new certificate. If macOS says it is not valid, add Apple's intermediate, `DeveloperIDG2CA.cer` from apple.com/certificateauthority (tested: it was missing here).

### What the release script does

A new `release.sh`, which shares the building of the `.app` with `run.sh` (move that part into `make-app.sh`):

1. `cargo build --locked --release`, and make the `.app` as `run.sh` does now.
2. **Stop if the ad blocker or TypeScript couldn't be downloaded.** `run.sh` carries on without them, which is right while developing, but a release without an ad blocker must not happen.
3. Put the version from `Cargo.toml` into `Info.plist`: `CFBundleShortVersionString` (`0.2.0`) and `CFBundleVersion`, which must grow with each release.
4. Sign:
   `codesign --force --options runtime --timestamp --entitlements macos/entitlements.plist --sign "Developer ID Application: <Name> (<TEAMID>)" change-browse.app`
   - `--options runtime` turns on the **hardened runtime**, which notarisation requires.
   - The hardened runtime blocks the camera and the microphone unless the app asks for them. So the new `macos/entitlements.plist` has `com.apple.security.device.camera` and `com.apple.security.device.audio-input`. Without them, video calls break without any message (read).
   - No JIT entitlement: QuickJS doesn't compile, and WebKit's own processes are signed by Apple (inferred; check that pages and mods work in a hardened build before the first release).
5. Put it in a disk image with a link to Applications: `hdiutil create`, then sign the image too.
6. `xcrun notarytool submit change-browse-0.2.0.dmg --keychain-profile change-browse-notary --wait`. If it fails, `xcrun notarytool log <id>` says why.
7. `xcrun stapler staple` the image.
8. Check like a stranger's Mac would: `spctl --assess --type open --context context:primary-signature -v` on the image, and `spctl -a -vv` on the app inside.

Apple Silicon only: macOS 26 was the last for Intel Macs, so `arm64` is enough.

**Done when** the image, downloaded with a browser on another Mac or user account, opens with only the usual "downloaded from the internet" question.

## 2. Installing a new version, and Check for Updates

### Reinstalling keeps everything

**Yes, you can drag a new version over the old one, and everything stays.** Nothing that you keep is inside the app (read in the code):

- Your config folder: `~/.config/change-browse/`
- Tabs, history and the data of data mods: `~/Library/Application Support/dev.changebrowse.browser/`
- Logins, cookies and website data: WebKit keeps them under the bundle ID, in `~/Library/WebKit/` and `~/Library/HTTPStorages/`

A config links to the app's own mods, so it gets their new versions. The browser never changes the rest of a user's config. Saved data is upgraded by itself, with a backup first (`src/storage.rs`).

What to watch for:

- **The same bundle ID, always.** A different one starts from nothing.
- **The same signature.** macOS remembers that you allowed the camera for this app by its bundle ID *and* its signature. With Developer ID signing, the next version is the same app to macOS. Ad hoc builds aren't, so macOS asks again after each build. That is one more reason for step 1.
- **Quit before replacing.** Finder asks whether to replace the app. Say so on the download page.
- **Going back to an older version** can't read data that a newer one has upgraded. It says so and changes nothing (`storage.rs`, tested by `data_from_a_newer_version_is_left_alone`). Say so on the website too.
- **Opening it from the disk image** runs it from a read-only copy. It works, but say "drag it to Applications".

### Check for Updates

A menu **Help** with **Check for Updates…**, which opens `https://describebrowser.com/download` in a tab. You download the new version there and drag it over the old one. No updater in the app.

Mods first, so it isn't hard-coded:

- `layout.json` can already fill the menus Tabs and Mods. Add `help` beside them (`src/layout/layout_file.rs`, the menu bar in `src/menu_bar.rs`, `schemas/layout.schema.json`).
- Every template gets the item:
  `{ "title": "Check for Updates…", "action": "tab-opener.openTypedText", "arguments": { "text": "https://describebrowser.com/download" } }`
- The version, two choices. **Open question.**
  - Simplest: no version in the address. The website says to compare with **change-browse → About change-browse**.
  - Or the website tells you: mods get the app's version from the core (a new fact, `getBrowserVersion()`), and `tab-opener` gets an action `openCheckForUpdates` that adds `?version=0.2.0`. The core only gives the fact, so this stays a mod.
- Add **About change-browse** to the app menu, with the version. AppKit draws that window by itself (`orderFrontStandardAboutPanel:`).

Update `src/mod_finder/index_for_agents.md`, the skill and the schema, and a step in `test-config/`.

## 3. Crash reports and logs

**Done on 19 December 2026.** Built as below, except:

- The log is a copy of everything written to stderr, through a pipe, instead of a layer of the `tracing` subscriber. `MessageKeeper` is unchanged.
- When a page's process crashes, the page reloads once. If it crashes again within 60 s, the failure page from step 4 says "This page stopped working" instead, so a page can't crash over and over.

### How other browsers do it

- **Chrome** uses Crashpad. A small second process watches the browser. When it crashes, it writes a "minidump" (the state of each thread) to `~/Library/Application Support/Google/Chrome/Crashpad/`, and sends it to Google if you agreed. `chrome://crashes` lists them. Its own log file is off unless you start it with `--enable-logging`.
- **Firefox** works the same way, with its own crash reporter. Reports wait in `~/Library/Application Support/Firefox/Crash Reports/`, and `about:crashes` lists them.
- **Safari** has nothing of its own. macOS writes a report for every app that crashes, to `~/Library/Logs/DiagnosticReports/Safari-<date>.ips`, which Console shows. It logs to the unified system log (`os_log`).
- **The macOS custom** for an app's own log files is `~/Library/Logs/<App name>/`. Console shows that folder under "Log Reports".

Chrome and Firefox need servers to receive reports. We have none, and an open-source browser shouldn't send anything. So we do it like Safari, plus a file of our own that people can attach to a GitHub issue.

### What we build

1. **Let macOS write the report.** Set `panic = "abort"` in the release profile. A Rust panic then becomes a crash, and macOS writes an `.ips` report with every thread, like for a crash in WebKit or AppKit. Keep the names of functions in the release build: `debug = "line-tables-only"`, so the report also has file and line. Today a panic just ends the program, with nothing written anywhere (read).
2. **Our own crash file, before that.** A panic hook writes `~/Library/Logs/change-browse/crash-<time>.txt`: the message, where, a backtrace, the version, and the version of macOS. Shorter and easier to read than the `.ips`.
3. **A log file.** Everything that goes to the terminal now (`eprintln!` in `main.rs`, the problems of mods, storage warnings) also goes to `~/Library/Logs/change-browse/browser.log`. At most 5 MB, then `browser.1.log`, keeping 3. **No addresses or page text**, because a log may be attached to a public issue. Only the website's host where it matters, such as for a failed load.
   - `tracing` already has a global subscriber, `MessageKeeper` in `src/mod_runtime/messages_from_mods.rs`, which collects what mods print. There can only be one, so it becomes one layer of a subscriber that also writes the file. This is a new small box, **Logging**, which owns the folder and the file.
4. **When a page's process crashes.** WebKit runs each page in its own process. Implement `webViewWebContentProcessDidTerminate:` in `src/web.rs` to write it to the log. WebKit reloads the page by itself when this isn't handled (read in WebKit's source, `WebPageProxy::dispatchProcessDidTerminate`), so we only log it and then reload as before.
5. **Tell you after a crash.** At the next start, if there is a crash file that is newer than the last start, the problem list shows "change-browse quit unexpectedly. The report is in …", once.
6. **A way to find them.** No menu item: other browsers have none either. The crash notice gives the path, Console lists the folder, and the README says where it is.

**Test:** unit tests for the log file (turning over at 5 MB, no addresses), and for the crash notice (a fake crash file). A step in `test-config/` that crashes on purpose and looks for the notice. To try the real thing, an argument `--crash-on-purpose` in debug builds only.

## 4. A page when a page fails

**Done on 19 December 2026**, as below.

Today a page that can't load shows nothing, or the last page. The browser sends `page.onLoadFail` to mods, but no shipped mod uses it (read).

**For now, a plain page that the core makes.** It isn't a mod, as you said. Later a mod can take it over through `page.onLoadFail`.

- In `src/web.rs`, when `didFailProvisionalNavigation` reports an error that wasn't on purpose (`was_on_purpose` already exists), load a small page made of HTML instead. It says what went wrong in words ("This website's address wasn't found"), shows the address, the error's domain and number (`NSURLErrorDomain −1003`), and a **Try Again** button.
- **Show it under the failed address**, so that the address field, Reload and Back work. Safari does this with WebKit's private `_loadAlternateHTMLString:baseURL:forUnreachableURL:`. If macOS ever removes it (`respondsToSelector:`), fall back to `loadHTMLString:baseURL:`. The project already allows private WebKit features outside the App Store (roadmap).
- That page runs as the failed website, so **everything in it is escaped**, and a `Content-Security-Policy` allows no script except the one line of Try Again.
- Light or dark like the browser: the page already gets the right appearance, so `prefers-color-scheme` is enough.
- Not for `didFailNavigation`, where part of the page is already showing.
- Certificate errors also come here. There is no "visit anyway". That is the safe default for now.

Everything stays inside the Web box, so no interface changes. **Test:** unit tests that the HTML escapes the address and message, and which errors get the page. A step in `test-config/`: open `http://change-browse-test.invalid` and see the page.

## 5. Sign-in dialogs and `prompt()`

### What HTTP sign-in is

Most websites have a login form in the page. But some ask in the HTTP protocol itself: the server answers `401` with `WWW-Authenticate: Basic`, and **the browser** must show a dialog for a name and password. Home routers, printers, test servers and company intranets do this. Proxies can ask the same way.

WebKit asks the app with `webView:didReceiveAuthenticationChallenge:completionHandler:`. We don't implement it, so WebKit answers "no" by itself, and you only see the server's "401 Unauthorized" page. You can't log in at all (read).

The same method is also asked about the website's certificate (TLS) and client certificates. Those keep WebKit's default answer.

### What we build

**`prompt()` is done (19 December 2026). Sign-in isn't built**: everything about `SignIn` below is still to do.

- **`prompt()`** isn't built either: `runJavaScriptTextInputPanelWithPrompt:` isn't in `src/web.rs`, so a website's `prompt()` gets `null` at once (read). `alert()` and `confirm()` work.
- Two new questions in `src/page_questions.rs`:
  - `TypeText { message, default_text, answer: WaitingAnswer<Option<String>> }`, for `prompt()`.
  - `SignIn { host, realm, sent_without_encryption, answer: WaitingAnswer<Option<(String, String)>> }`. "Sent without encryption" is for `http:` with Basic, where the dialog warns that the password can be read on the way.
- **The dialog is the system's**, as for `alert()`. GPUI's dialogs have no text fields, so these two use AppKit's `NSAlert` with a text field (or a name field and a password field) as its accessory view, as a sheet on the window. A small part of the Page questions box, `native_text_dialogs.rs`, does this. Testing goes through the same fake answers as the other questions.
- It shows the true host, like every question of a page.
- The password is used for this session only (`NSURLCredentialPersistenceForSession`). Saving it in Apple Passwords comes with [plan 28](28-passwords-with-apples-browser-list-plan.md).
- After 3 wrong tries for the same request, answer "no", so a broken server can't ask forever.
- One question at a time, and a closed tab answers "no", like the questions that exist.

**Test:** with the fake web engine, both questions arrive and their answers reach the page. A step in `test-config/` for `prompt()`. For sign-in, a checklist step with `https://httpbin.org/basic-auth/user/pass` (needs the internet; the step says so).

## 6. Clearing cookies and site data

Two new actions for mods, as you suggested:

- **`browser.clearCookies`**: only cookies. You are logged out everywhere, and other website data stays.
- **`browser.clearSiteData`**: everything that websites keep: cookies, local storage, IndexedDB, caches, service workers.

Both are WebKit's `removeDataOfTypes:modifiedSince:` from the beginning of time, on the one data store (`src/web.rs`). The action finishes when WebKit says that it has. The data of site mods, such as the ad blocker's, is kept apart by WebKit and stays (inferred; check).

They don't ask first. Like **Clear history** in `history-page`, the mod that offers a button asks.

- Boxes: `src/actions.rs` → the Browser box → a new method on the `WebEngine` trait, `clear_website_data(kind, when_done)` → the Web box. The fake web engine records the call.
- Update `types/`, the skill, `index_for_agents.md`, the shortcuts schema (these actions can be put on a key).
- **Test:** the action reaches the engine with the right kind, and a mod's `await runAction(...)` finishes. A step in `test-config/`.

## 7. VoiceOver

### What is wrong

VoiceOver can read our own interface, through AccessKit, which GPUI uses. But it can't reach the web page at all. AccessKit takes over the list of what the window contains (`accessibilityChildren` in `accesskit_macos/src/subclass.rs`), and lists only GPUI's elements. The `WKWebView` is a real view inside the window, but it isn't in that list, so VoiceOver never sees it (read; also reported in [zed#67316](https://github.com/zed-industries/zed/pull/67316)).

### What a fix needs

- **Add the pages to the list.** Patch AccessKit's or GPUI's macOS code so that `accessibilityChildren` returns AccessKit's elements *plus* each native view that GPUI places, in the order they appear on screen. The `WKWebView` then reports its own contents, as in Safari.
- **Find by pointer.** Also patch `accessibilityHitTest:`, so that pointing at the page finds the page.
- **Pages that aren't showing** must be left out.
- **Use it in our own fork** of `gpui-pre-macos` with `[patch.crates-io]`, and offer the patch to Zed.
- **Check our own interface:** the shipped mods give labels to icon buttons (`accessibility_label` exists), and the new dialogs above are AppKit's, which work already.

### Is it easy?

**Medium: about 100 lines in someone else's code, and a fork to keep until it is merged upstream.** The work is small, but the risk is in keeping a fork of GPUI up to date. Your docs say "Must before public release" (WEB-13). My suggestion: release without it, say so on the website, and do it soon after. **Your decision.**

## 8. Licence

**Done in this change: Apache License 2.0.** `LICENSE` at the top, `license` in `Cargo.toml`, and a section in the README.

Why this one:

- GPUI and gpui-shell are Apache-2.0, and almost every other dependency is "MIT or Apache-2.0". None is GPL (checked with `cargo metadata`: the others are BSD, ISC, Zlib, MPL-2.0 and similar, which all allow it).
- It includes a patent grant, which MIT doesn't.
- **uBlock Origin Lite is GPL version 3. That is fine.** We ship it unchanged, as a separate program beside the browser, which the GPL calls an "aggregate". It doesn't make the browser GPL. What we must do, and already do: ship its licence (`licenses/ublock-origin-lite.txt` and its own `LICENSE.txt`), and say where its source is. Mods don't link to its code.
- The Inter font (SIL OFL) and Lucide's icons (ISC) also allow it. Their licences are in `licenses/`.

If you'd rather have a licence that forces changes to stay open (MPL-2.0 or GPL-3.0), say so before the first release, while you are the only author.

## 9. The bundle ID, later

`dev.changebrowse.browser` is in `macos/Info.plist` and `src/mod_finder.rs`. Logins, cookies, saved data and the camera permission are all kept under it, so **changing it after the first release loses everything for everyone**. Choose the final one, probably `com.describebrowser.browser`, before the first public download. The same goes for the app's name, which is in the path of the log folder and the data folder.

## Not decided

- **Opening links from other apps**, and being the default browser: not built, and not in this plan. Do you want it before release? It needs `CFBundleURLTypes` in `Info.plist` and handling the addresses that macOS sends.
- **The version in Check for Updates**: in the address, or only in About? (Step 2.)
- **Clearing data for one website**: should the actions take `{ "site": "example.com" }`? (Step 6.)
- **VoiceOver before or after the first release?** (Step 7.)

## Black box changes

- **Layout and Menu bar:** a third menu, Help, from `layout.json`.
- **Core API for mods:** the version of the browser, if we choose that.
- **Actions → Browser → Web:** `clear_website_data`.
- **Web → Page questions:** two new questions, `TypeText` (done) and `SignIn`.
- **New box, Logging (done):** owns the log folder. `main.rs` sets it up first, after commands. It copies stderr, so the Mod runtime is unchanged. The Problem list gets the crash notice from it, through `OutsideWorld`.

Update [the map](architecture.html) with each step.
