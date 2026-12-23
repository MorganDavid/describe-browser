# Changes

The newest first. `release.sh` publishes the section of the version in `Cargo.toml` as the notes of its release.

## 0.4.0

- A website with a bad certificate gets a warning that says what is wrong. The way on is behind Show Details, and a revoked certificate has none.
- A red lock with a cross shows beside the address when a connection is insecure. Click it to see why. A config that you made before needs `renderConnectionProblem` in its address field.
- A website that answers with an error and nothing to read gets a page that explains it.
- Cmd+Shift+C copies the address of the tab in front, with `tab-organizer.copyAddressOfTabInFront`. A config that you made before needs the line in its `shortcuts.json`.
- Tabs tell mods about their `certificate`, and `renderConnectionProblem` from `core/component-library` draws the red lock.
- View and data mods can copy text with `copyTextToClipboard` from `core/clipboard`.

## 0.3.0

- Vertical tabs has Glance: a link for a new tab, or a Shift-click, opens in a card over the page. Cmd+L types into it.
- In vertical tabs, Ctrl+Tab goes back through tabs in the order you viewed them, as in Arc. Hold Ctrl and press Tab again to go further back.
- A line in `shortcuts.json` can run another action when its keys are let go: `whenModifiersAreReleased` and `whenKeyIsReleased`.
- The window follows macOS light and dark. Mods can choose system, light or dark.
- The theme has `dimmed`, for what goes back behind something in front.
- A tab's `label` is now `hiddenTabKind`, and a tab can be left out of tab lists with `isLeftOutOfTabLists`.
- `link.onPress` says `defaultWhere` too.
- The Arc template is gone.
- The guide sends agents to the source on GitHub when a problem needs a change to the browser, and lets them open an issue there if you agree.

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
