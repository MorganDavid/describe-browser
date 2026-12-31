# Changes

The newest first. `release.sh` publishes the section of the version in `Cargo.toml` as the notes of its release. What can stop working in a config that was made before is under "Breaking changes" of a version, with what to change. The browser writes this file to `reference/CHANGELOG.md` in the setup folder, for agents.

## 0.5.0

- A terminal in the window, with your login shell. In a new `vertical-tabs` or `horizontal-tabs` config, Cmd+J shows and hides it. It runs only once you allow it, with the button in the terminal or Describe → Allow Terminals. It starts in `scratchpad/` in the browser's data folder, whose `AGENTS.md` names your setup folder.
- An agent in a terminal can use the tools that web pages offer, on the sites you allow in a dialog. Add `describe-browser mcp` as an MCP server of your agent once, in that terminal, such as `claude mcp add describe -- describe-browser mcp`.
- Site mods can hold skills for agents, in `skills/<name>/SKILL.md`. They tell an agent in a terminal how to work on the sites of the mod.
- While it works on a site mod, an agent in a terminal can ask you for full access to one tab on one site, for 15 minutes, to run scripts, take pictures and read the console.
- Site mods can run programs on your Mac that you allow, named in `commandsOnThisMac` of their `mod.json`.
- Themes can set the 16 colours of terminals, `terminal_black` to `terminal_bright_white`.
- In a terminal, only keys with Cmd run shortcuts, and those in `shortcutsThatAlsoWorkInsideTerminals` of `shortcuts.json`. The shell gets the others.
- Mods → Show All Mods… opens a window of the browser's own that no mod can change. It says what each mod can do: open any web page, read the text of pages, keep secrets, which websites it sends data to or changes, and which programs it can run.
- View and data mods can get and send data with `fetch`, only from the websites in `websitesThisModMayFetchFrom` of their `mod.json`.
- View mods can show images from websites with `Image.new("https://…")`, such as the cover of an album, only from the websites in `websitesThisModMayShowImagesFrom` of their `mod.json`. Mods → Show All Mods… lists them.
- View and data mods can keep secrets, such as a token, in your Keychain, with `core/secrets` and `"permissions": ["secrets"]` in their `mod.json`.
- Agents get finished example mods in `reference/example-mods/`, each with a README. The first is Spotify controls: a small player below the tabs, and a box with what is up next.
- A `TextField` can hide what is typed, with `hide_what_is_typed()`.
- A panel or terminal that you resize no longer jumps back to its old size in the middle of a drag.
- The ad blocker allows everything that open.spotify.com loads, also ads, because it took songs for ads and Spotify said that it “can't play this right now”.

### Breaking changes

For an agent whose user has a config from before 0.5.0: do each part below that fits `configs/<config>/`, in this order. Parts 1 to 4 mend what stopped working. Part 5 adds the terminal, which a config made before doesn't have. Then run `check`, as `SKILL.md` says, until it finds nothing. The browser never changes a config by itself.

#### 1. A mod that opens web pages needs a permission

- What you see: `openTab() needs "tabs:open-any-page" in "permissions" of this mod's mod.json`, or the same with `navigateTab()`. New tabs, the search box, History and Duplicate do nothing.
- What to do: add `"permissions": ["tabs:open-any-page"]` to the `mod.json` of each view or data mod that opens web pages. Only `mod://` addresses need nothing.
- In a config made from a template, these are:
  - every template: `tab-opener` and `history-page`
  - `vertical-tabs`: also `vertical-tabs`, for Duplicate in the menu of a tab, and `search-box`
  - `horizontal-tabs` and `windows-98`: also `horizontal-tabs`
- Also:
  - your own mods with `openTab`, `navigateTab`, or `SearchSuggestions` or the tab menu of `core/component-library`
  - your own copy of `tab-organizer`, `history` or `how-to-modify-browser`
- A mod whose `mod.json` is only a link, with `"use"`, needs nothing: the mod in the app has it.

#### 2. A mod that finds text in pages needs a permission

- What you see: `findInPage() needs "pages:read-text" in "permissions" of this mod's mod.json`. Find in the page finds nothing.
- What to do: add `"permissions": ["pages:read-text"]` to the `mod.json` of each view or data mod with `findInPage`. In `windows-98` that is `find-in-page`, and so is your own copy of it. A link with `"use"` needs nothing.
- A mod that needs both has `"permissions": ["tabs:open-any-page", "pages:read-text"]`.

#### 3. The app mod `installed-mods-list` is gone

The browser has the window Mods → Show All Mods… instead, and puts that item in the menu Mods itself.

- What you see: `the app has no mod "core/installed-mods-list"`.
- What to do:
  - delete the folder `mods/installed-mods-list`
  - in `layout.json`, delete the line with `"mod": "installed-mods-list"` in `floating`
  - in `layout.json`, delete the item “Show All Mods…” in `menu`, and `"mods": [ ]` around it if nothing else is in it
  - delete lines in `shortcuts.json` and code in mods that run `installed-mods-list.openFloatingPanel`
  - in `windows-98`, that code is the menu Help and the button Channels, in `mods/horizontal-tabs/bars-of-internet-explorer.js`

#### 4. Other things that are gone

- `core/mods`, with `getInstalledMods()`, is gone, and nothing takes its place. Delete the import and what used it. The user sees their mods in Mods → Show All Mods….
- A mod in a folder that starts with a dot, such as `mods/.mine`, no longer runs: `the folder of a mod can't start with a dot`. Give its folder another name, and use that name in `layout.json`.

#### 5. Add the terminal

Nothing stops working without these. Ask the user if they want a terminal first.

- `vertical-tabs`: in `layout.json`, add this as the last item of the outer `row`, after the `column` with the page: `{ "terminalId": "main", "size": 480, "min": 240, "hidden": true }`
- `horizontal-tabs`: in `layout.json`, put the page in a row with the terminal. In place of `{ "pages": true }`: `{ "row": [ { "pages": true }, { "terminalId": "main", "size": 480, "min": 240, "hidden": true } ] }`
- `windows-98` has no terminal. It can get one in the same way, in a `row` or `column`.
- In `shortcuts.json`, add both lines:
  - `"cmd-j": { "action": "terminal.showOrHidePanel", "arguments": { "terminalId": "main" } }`
  - `"shortcutsThatAlsoWorkInsideTerminals": ["ctrl-tab", "ctrl-shift-tab"]`. Without it, Ctrl+Tab goes to the shell and doesn't change tabs while the terminal has the keyboard
- Tell the user to allow terminals themselves: the button in the terminal, or Describe → Allow Terminals. Never try to allow them yourself.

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
