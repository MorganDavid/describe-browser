# Changes

The newest first. `release.sh` publishes the section of the version in `Cargo.toml` as the notes of its release. What can stop working in a config that was made before is under "Breaking changes" of a version, with what to change. The browser writes this file to `reference/CHANGELOG.md` in the setup folder, for agents.

## 0.5.0

- Mods → Show All Mods… opens a window of the browser's own that no mod can change. It says what each mod can do: open any web page, read the text of pages, keep secrets, which websites it sends data to or changes, and which programs it can run.
- View and data mods can get and send data with `fetch`, only from the websites in `websitesThisModMayFetchFrom` of their `mod.json`.
- View mods can show images from websites with `Image.new("https://…")`, such as the cover of an album, only from the websites in `websitesThisModMayShowImagesFrom` of their `mod.json`. Mods → Show All Mods… lists them.
- View and data mods can keep secrets, such as a token, in your Keychain, with `core/secrets` and `"permissions": ["secrets"]` in their `mod.json`.
- Agents get finished example mods in `reference/example-mods/`, each with a README. The first is Spotify controls: a small player below the tabs, and a box with what is up next.
- A `TextField` can hide what is typed, with `hide_what_is_typed()`.
- A panel or terminal that you resize no longer jumps back to its old size in the middle of a drag.
- The ad blocker allows everything that open.spotify.com loads, also ads, because it took songs for ads and Spotify said that it “can't play this right now”.

### Breaking changes

- A view or data mod that opens web pages needs a line in its `mod.json`: `"permissions": ["tabs:open-any-page"]`. Without it, `openTab` and `navigateTab` fail with `openTab() needs "tabs:open-any-page" in "permissions" of this mod's mod.json`. Only `mod://` addresses need nothing. In a config made from a template, add it to:
  - every template: `tab-opener` and `history-page`
  - `vertical-tabs`: also `vertical-tabs`, for Duplicate in the menu of a tab, and `search-box`
  - `horizontal-tabs` and `windows-98`: also `horizontal-tabs`
  - your own mods with `openTab`, `navigateTab`, or `SearchSuggestions` or the tab menu of `core/component-library`
  - your own copy of `tab-organizer`, `history` or `how-to-modify-browser`. A link with `"use"` needs nothing
- A view or data mod that finds text in pages with `findInPage` needs `"permissions": ["pages:read-text"]` in its `mod.json`. In `windows-98` that is `find-in-page`, and so is your own copy of it. A mod that needs both has `"permissions": ["tabs:open-any-page", "pages:read-text"]`.
- The app mod `installed-mods-list` is gone, because the browser has the window instead. In a config that was made before:
  - delete the folder `mods/installed-mods-list`
  - in `layout.json`, delete the line with `"mod": "installed-mods-list"` in `floating`, and “Show All Mods…” in `menu`. The browser puts that item in the menu Mods itself
  - delete lines in `shortcuts.json` and code in mods that run `installed-mods-list.openFloatingPanel`. In `windows-98`, that is the menu Help and the button Channels, in `mods/horizontal-tabs/bars-of-internet-explorer.js`
- `core/mods`, with `getInstalledMods()`, is gone.

## 0.4.0

- A website with a bad certificate gets a warning that says what is wrong. The way on is behind Show Details, and a revoked certificate has none.
- A red lock with a cross shows beside the address when a connection is insecure. Click it to see why.
- A website that answers with an error and nothing to read gets a page that explains it.
- Cmd+Shift+C copies the address of the tab in front, with `tab-organizer.copyAddressOfTabInFront`.
- Tabs tell mods about their `certificate`, and `renderConnectionProblem` from `core/component-library` draws the red lock.
- View and data mods can copy text with `copyTextToClipboard` from `core/clipboard`.

### Breaking changes

- A config that you made before needs `renderConnectionProblem` from `core/component-library` in its address field, or no red lock shows.
- A config that you made before needs the line `"cmd-shift-c": "tab-organizer.copyAddressOfTabInFront"` in its `shortcuts.json`.

## 0.3.0

- Vertical tabs has Glance: a link for a new tab, or a Shift-click, opens in a card over the page. Cmd+L types into it.
- In vertical tabs, Ctrl+Tab goes back through tabs in the order you viewed them, as in Arc. Hold Ctrl and press Tab again to go further back.
- A line in `shortcuts.json` can run another action when its keys are let go: `whenModifiersAreReleased` and `whenKeyIsReleased`.
- The window follows macOS light and dark. Mods can choose system, light or dark.
- The theme has `dimmed`, for what goes back behind something in front.
- A tab can be left out of tab lists with `isLeftOutOfTabLists`.
- `link.onPress` says `defaultWhere` too.
- The guide sends agents to the source on GitHub when a problem needs a change to the browser, and lets them open an issue there if you agree.

### Breaking changes

- A tab's `label` is now `hiddenTabKind`.
- The Arc template is gone. A config that was made from it stays.

## 0.2.0

- Mods draw the lines between panels and what's behind the window buttons.
- Double-click a line to reset the sizes beside it.
- Mods place the macOS window buttons with `SystemTrafficLightButtons`.
- `cornerRadius` rounds the page; new template: arc.
- Vertical tabs has a frame that moves the window.
- "Copy for agent" button beside each error.
- Glance: `TabPage` for mods, tab labels, per-page corners, floating panels.
- Links from other apps open in a new tab; "Make Describe the Default Browser".
- Windows 98 theme in dark mode.
- Arc-style favorites, pinned tabs that stay when closed, renaming tabs.
- Mods can drag the edge of their panel to resize it.
- Without a tab, the page area keeps its rounded corners.

## 0.1.0

- The first release.
