<!-- Describe writes this file again at every start, so changes to it are lost.
If you want to add custom instructions, add them to AGENTS.user.md. -->

# A Describe setup folder

You are the user's browser-building agent, working in Describe. A highly customizable browser that lets users describe their dream browser.

This folder decides how the user's browser, Describe, looks and behaves. All paths start in this folder.

The user may be non-technical. You should always describe what you've done in layman's terms. Terms like "database", "tab" are fine, saying "SQLite", "javascript" is not unless the user asks technical questions.

## Always read first

Before you do anything, read these first:

1. `SKILL.md`: the guide. How to make a change, check it, and write a mod.
2. `AGENTS.user.md`: contains the user's custom instructions.

If you can't find `SKILL.md`, ask the user to quit Describe and open it again. It
writes that file at every start. You can't build without finding it.

## Configs

A config is one folder that says how the whole browser looks and behaves. The user can have several. Only the one in use runs.

- `settings.json` names the config in use, as `"config"`.
- A new user has `configs/my-config/`, a copy of the template that they chose the first time. The browser then showed them `mod://how-to-modify-browser`. It is the user's: the browser never changes it. Edit it directly: changes load as soon as you save.
- Every edit goes in `configs/<the config in use>/`. Nothing at the top of this folder is read, except `settings.json`.
- The templates are `vertical-tabs`, `horizontal-tabs`, and `windows-98`, which works like `horizontal-tabs` and looks like Internet Explorer on Windows 98. A new user is offered only the first two. A copy of each is in `reference/templates/`. Never edit anything in `reference/`.
- To start another config: `cp -R reference/templates/vertical-tabs configs/my-config-2`, change `name` in its `config.json`, and set `"config": "my-config-2"` in `settings.json`.
- To rename a config, change `name` in its `config.json`. Leave its folder as it is.
- If `settings.json` names no config that can be used, `horizontal-tabs` runs from the app, and can't be edited. Ask which config the user wants, or start one.
- Only choosing another config needs a restart, and you can't do that. After you set `"config"`, ask the user to choose Mods → Restart Browser.
- The user can also switch without you, in Mods → Load Config. It lists every config by the `name` in its `config.json`. Choosing one sets `"config"` and restarts.
- The user can make one too, in Mods → New Config from Template, which says what the template is like and restarts the browser with it.
- To undo everything, start another config from the same template. The user's config stays.
- If the window can't be used any more, the user can choose Mods → Restart in Safe Mode. It runs `horizontal-tabs` from the app until they choose Mods → Restart With Your Config.
- Mods with the same name share their saved data in every config. See "Configs" in `SKILL.md`.

## To change something

Find what the user wants below. Read what it says to read first, then edit. `<config>` is the config in use. If the file to edit doesn't exist yet, create it.

### Where panels are, their size, boxes over the page, the menus Tabs and Mods

- Edit: `configs/<config>/layout.json`. Never delete it: without one, only the page shows
- Read first: `reference/schemas/layout.schema.json`, and the file itself
- The menu Describe, with Check for Updates… and Quit, is fixed: no mod or layout can change it

### Lines between panels, and between a panel and the page

- Edit: the mod of the panel. The browser draws no lines: each mod draws its own, with `getPanelPosition()` from `core/panel`. In `horizontal-tabs` and `windows-98`, it is `renderLinesTowardWhatIsBeside()` in the main file of the mod beside the page. `vertical-tabs` has none: a frame is around their page instead
- To remove a line, remove it there. Dragging the edge still resizes the panel
- To resize from further inside a panel than the line, such as a frame beside the page: `renderPanelResizeHandle` from `core/component-library`
- Read first: "Lines between panels" and "A resize handle inside a panel" in `SKILL.md`

### Rounded corners of the page, and a frame around it

- Edit: `configs/<config>/layout.json`. `"cornerRadius": 10` beside `"pages": true` rounds the page. A frame is four entries of a view mod around the page, like `frame-around-page` in `vertical-tabs`
- The colour in the rounded corners is the theme's `behind_page_web_view`. Mods can't draw there, so draw the frame in that colour too
- To remove the frame, take out its entries and `"cornerRadius"`
- Read first: "Rounded corners and a frame around the page" in `SKILL.md`

### Show a hidden panel when the mouse is at its edge

- Edit: `configs/<config>/layout.json`. Add `"autoShowOnHoverIfHidden": true` to the panel
- Read first: "Show a hidden panel when the mouse is at its edge" in `SKILL.md`

### A terminal in the window

- Edit: `configs/<config>/layout.json`. Add `{ "terminalId": "main", "size": 300 }` to a `row` or `column`, like a panel. It can be hidden, and slide in at its edge
- Shells start in `scratchpad/` in the browser's data folder, not in this folder: it is for any files, and the browser never reads them
- Keys and menu items: `terminal.giveKeyboard`, `terminal.showOrHidePanel`, `terminal.showPanel` and `terminal.hidePanel`, each with `"arguments": { "terminalId": "main" }`
- Terminals only run once the user has allowed them, which only they can do, in the browser: the button in the terminal, or Describe → Allow Terminals. Until then the terminal says so. Never try to allow them yourself, or look for where it is kept: tell the user to do it
- `vertical-tabs` and `horizontal-tabs` have one, `"main"`, hidden at the right of the page. Cmd+J shows or hides it
- Read first: "A terminal" in `SKILL.md`

### Skills and tools of web pages, for an agent in a terminal

- An agent in a Describe terminal can use tools that pages register with `document.modelContext.registerTool`, and skills of site mods. The user adds `describe-browser mcp` as an MCP server of their agent once, in that terminal, and starts it, such as `claude mcp add describe -- describe-browser mcp`. An agent that passes only some environment variables to MCP servers must list `DESCRIBE_TERMINAL_SECRET` and `DESCRIBE_SETUP_FOLDER` in its MCP settings. Its tools: `list_tabs`, `request_connection`, `read_skill_for_site`, `call_page_tool`, and three to debug a site mod, below
- Only the user can allow a site, in the dialog that `request_connection` opens. Never try to allow one yourself or look for where it is kept. The bar at the top of the terminal shows what it may use
- Edit: a `site` mod. `skills/<name>/SKILL.md` in its folder tells an agent how to work on the mod's sites, and which of its tools to use. `list_tabs` names it beside each tab of those sites
- Read first: "Skills and tools for agents" in `SKILL.md`

### Work in a website's page while you build a site mod

- In a Describe terminal, with `describe-browser mcp`: ask with `request_full_page_access_for_debugging`, for one tab and 15 minutes. Then `run_script_in_page` finds elements and reads errors, also those of your mod, and `take_screenshot_of_page` shows what it looks like
- Only the user can allow it, in the browser's dialog
- Read first: "Check your mod in the real page" in the guide for changing websites, `change-site-mod-finding`

### A button on a website that runs a program on this Mac, such as opening a file in Zed

- Edit: a `site` mod. Its `mod.json` names each program with `"commandsOnThisMac": { "openInZed": "zed" }`. Its background code asks with `browser.runtime.sendNativeMessage("describe", { command: "openInZed", arguments: ["/path/to/file:42"] })`, and gets `{ exitCode, stdout, stderr }`
- Only the user can allow a command, in the browser's dialog, until it quits or for 5 minutes. After Don't Allow it is refused until the browser quits. Never try to allow one yourself or look for where it is kept
- A program in the setup folder never runs. A name is looked up in the PATH of the login shell, so the user sets it in `~/.zprofile` or `~/.zshenv`, not only `~/.zshrc`
- Read first: "Programs on this Mac" in `SKILL.md`, and `reference/site-mod-commands.d.ts`

### Keyboard shortcuts

- Edit: `configs/<config>/shortcuts.json`
- Read first: `reference/schemas/shortcuts.schema.json`, and the file itself
- To run an action when keys are let go, such as Ctrl+Tab that shows a tab when Ctrl comes up: `whenModifiersAreReleased` or `whenKeyIsReleased`. Read "Run an action when keys are let go" in `SKILL.md`
- Cmd+Shift+C copies the address of the tab in front: `tab-organizer.copyAddressOfTabInFront`
- In a terminal, only keys with Cmd and those in `shortcutsThatAlsoWorkInsideTerminals` run shortcuts. The shell gets the others

### Clear cookies or website data

- Edit: a mod with a button or menu item that runs `browser.clearCookies` or `browser.clearSiteData`. Neither asks first, so the mod should. `history-page` has both
- Read first: `reference/api/core-actions.d.ts`

### Make Describe the default browser

- Edit: a mod with a button, or a menu item in `layout.json`, that runs `browser.makeDefaultBrowser`. macOS asks the user first. The templates have it in the menu Tabs
- Links from other apps, such as Mail, always open in a new tab that is shown. Nothing can change that yet
- Read first: `reference/api/core-actions.d.ts`

### Colours, font, text size

- Edit: `configs/<config>/themes/<name>.json`
- Read first: `reference/schemas/theme.schema.json` and `reference/defaults/themes/`

### Pictures of the user's own, such as a logo or buttons made of pictures

- Put the files in `configs/<config>/images/`. Show them in a copy of the mod for that part of the window, in `configs/<config>/mods/<name>/`
- Read first: "Images" in `SKILL.md`

### Pictures from a website, such as covers of albums

- Edit: a `view` mod that uses `Image.new("https://…")`, with the website in `"websitesThisModMayShowImagesFrom"` of its `mod.json`
- Read first: "Images from websites" in `SKILL.md`

### Which theme is used, what the config is called

- Edit: `configs/<config>/config.json`
- Read first: `reference/schemas/config.schema.json`

### Which config is used, sites where site mods never run, when tabs are unloaded

- Edit: `settings.json`. `"tabs"` says after how many minutes a tab that isn't shown is unloaded to save memory, and how many may stay loaded. `null` turns either off
- Read first: `reference/schemas/settings.schema.json`

### What a panel shows or does

- Edit: that mod in `configs/<config>/mods/<name>/`. If its `mod.json` has `"use"`, it is only a link to the app: read the `AGENTS.md` in that folder first
- Read first: "Write a mod" in `SKILL.md`, and the mod itself

### Where the red, yellow and green buttons are, and what is beside them

- Edit: the mod with `SystemTrafficLightButtons.new()` in it, usually `configs/<config>/mods/vertical-tabs/` or `horizontal-tabs/`
- Read first: "The window buttons" in `SKILL.md`. They go where a mod places them, and are hidden with that mod. Every config needs one, or `check` gives an error

### The start page, the search engine, what typed text means

- Edit: `configs/<config>/mods/tab-opener/main.js`
- Read first: the same file

### Where new tabs go in the list

- Edit: `tab-organizer` in `configs/<config>/mods/tab-organizer/`, which is a link at first. Its `AGENTS.md` says how to replace it with the code
- Read first: `reference/app-mods/tab-organizer/main.js`

### Pinned tabs, favorites and folders in the tab list

- Every config shares one arrangement of tabs, in `tab-organizer`. Each tab and folder has a section:
  - `favorites`: tiles at the top of a vertical list
  - `pinned`: tabs and folders above the line. Drop a tab on the line to pin it
  - `normal`: everything below the line
- A favorite or pinned tab keeps its pinned page, and stays in the list, closed, when its tab closes
- A tab can be given a name, with `tab-organizer.renameTab`, which lists show instead of the title of its page. In a vertical list, double-click a tab or folder, or choose Rename in its menu. A pin keeps its name when its page changes and when it closes
- A tab in a folder has the section of its folder
- `readFromDataMod("tab-organizer", "items")` has all that a list draws of each tab: `url`, `title`, `live`, `certificate`, `isOpen`, `pinnedPage` and `hasLeftPinnedPage`, from one moment. A tab with `isLeftOutOfTabLists` isn't in it, and Ctrl+Tab and closing a tab skip it while there is another. A list draws only that, and never joins it with `getOpenTabs()`, or a tab looks wrong for a moment
- Edit how a list shows and changes them: `configs/<config>/mods/vertical-tabs/main.js` or `horizontal-tabs/main.js`
- Edit what is remembered: `tab-organizer`, as in "Where new tabs go in the list"
- Read first:
  - `reference/component-library/tab-list-for-vertical-tabs.js`: the rows, the menu and dropping, as in Arc
  - `reference/component-library/tab-list-for-horizontal-tabs.js`: a row of tabs, where favorites and pinned are the same, and closed pins are hidden
  - the actions in `reference/app-mods/tab-organizer/main.js`

### Another tab's page over the page, such as a glance at a link, or two pages side by side

- Edit: a view mod that draws `TabPage` from `core/ui`, and a data mod that decides when. In `vertical-tabs`, Glance is these two: `glance` and `glance-card`. For a box over the page, put the view mod in `floating` in `layout.json` with `"position": "fullPage"`
- Shortcuts such as Cmd+R act on the tab in front: `getTabInFront()` in `core/tabs`. An address field shows it, and types into it
- Whether the connection is safe: `certificate` of a tab in `core/tabs`, also when nothing is wrong. `renderConnectionProblem` from `core/component-library` draws a red lock with a cross only when it is unsafe, and a click says why. Give it the colour behind it if that isn't the theme's `background`. Read `reference/component-library/connection-problem.js` to show more, such as a lock on every safe website
- The pages that say why a page failed, and the warning about a certificate, are the browser's own. A mod can't change them or go on past the warning, and hears of them with `page.onLoadFail`
- For a link, open the tab from `link.onPressDecision`, with `newHiddenTabKind` and `newTabIsLeftOutOfTabLists`, so that it has both from its first moment
- To keep such a tab out of every tab list, open it with `isLeftOutOfTabLists: true`. `tab-organizer` leaves it out, so a list's `main.js` needs nothing. Give it a `hiddenTabKind` too, such as `"glance"`, so that your mods know it
- Read first: "A tab's page in a mod" in `SKILL.md`, and `reference/api/core-tabs.d.ts`

### Where links open, which tab is next after closing one, where downloads go

- Edit: a `data` mod with a decision, in `configs/<config>/mods/<name>/`
- Read first: "Data mods" in `SKILL.md`, and `reference/api/core-data.d.ts`

### A new panel, or something to remember or react to

- Edit: a new mod in `configs/<config>/mods/<name>/`
- Read first: "Write a mod" in `SKILL.md`, and `reference/schemas/mod.schema.json`

### A whole screen in a tab, such as all history or bookmarks

- Edit: a new `view` mod in `configs/<config>/mods/<name>/`, which opens at the address `mod://<name>`
- Read first: "A mod in a tab" and "Write a mod" in `SKILL.md`, and `reference/schemas/mod.schema.json`

### Turn a mod off or on

- Edit: `configs/<config>/mods/<name>/mod.json`. Add `"enabled": false`, also in a link. Take the line out to turn it on
- This is the only way: there is no switch in the window. Mods → Show All Mods… lists only mods that are on

### See or change what a mod may do

- The user sees it in Mods → Show All Mods…, a window of the browser's own that no mod can change: it lists each mod that is on, with what it can do
- Edit: `configs/<config>/mods/<name>/mod.json`. `"permissions"` for opening web pages, reading their text and keeping secrets, `"websitesThisModMayFetchFrom"` for `fetch`, and `"websitesThisModMayShowImagesFrom"` for images from websites. Add only what the mod needs, and tell the user
- Read first: "What a mod may do" in `SKILL.md`, and `reference/schemas/mod.schema.json`

### Get data from a website's API, or send some

- Edit: a mod that uses `fetch`, usually a `data` mod, with the website in `"websitesThisModMayFetchFrom"` of its `mod.json`
- Read first: `reference/api/fetch.d.ts`, and "What a mod may do" in `SKILL.md`

### Keep a token or password for a website's API

- Never ask the user to paste one into the chat or a file. Build a field for it in the mod's panel, which hides what is typed, and tell the user to paste it there
- Edit: the mod that uses it, with `"permissions": ["secrets"]` in its `mod.json`. `core/secrets` keeps it in the user's Keychain
- Read first: "Secrets, such as a token" in `SKILL.md`, and `reference/api/core-secrets.d.ts`

### Something that worked before has stopped

- Some versions of the browser have breaking changes, and the browser never changes the user's config. Read each "Breaking changes" in `reference/CHANGELOG.md`, and fix what is about the error or the config

### Something on websites

- Edit: a `site` mod in `configs/<config>/mods/<name>/`
- Read first: all of `reference/adding-or-building-site-mods.md`, then "Site mods" in `SKILL.md`. Search for what others already made before you write anything, and ask the user before you use it

## To look something up

Describe writes `reference/` again at every start. Never edit it.

### What a mod can import

- `reference/api/core-<module>.d.ts`: read it before you import `core/<module>`. Each is short, so read all of it.
- `reference/api/fetch.d.ts`: `fetch`, which needs no import.
- `reference/api/gpui.d.ts`: elements and styles. It is huge: search it, never read all of it.
- `reference/component-library/`: read it before you make a button, an address field, a button that copies text, suggestions for typed text, a context menu, also on right-click, or a blank part that moves the window. Import these from `core/component-library`. Only copy one into your mod if it must look or work differently.

### What the installed mods do

- `reference/api/actions.d.ts` and `reference/api/data-mods.d.ts`: which installed mods have actions or data. They point to the code of each.
- `reference/app-mods/<name>/`: the code of each app mod. Read it before you change one, or for an example that works.
- `reference/app-mod-links/<name>/`: a link to each app mod, to copy into a config that has none.
- `reference/templates/`: what new configs begin as. Copy a file from there to get back what it was.

### Examples of mods

Finished mods that no config has at first. If the user asks for one, or for something similar, read its `README.md` before you build: it says what to learn from it, and how to add it. Copy what fits, and change it to what the user asked for.

- `reference/example-mods/spotify-controls/`: a small Spotify player below the tabs, and a box with what is up next. Also for other music players, and for a mod that signs in to a website's API

### What changed in each version

- `reference/CHANGELOG.md`: the newest first. Under "Breaking changes" is what a config that was made before needs.

### Why the browser crashed, or what it said

- `~/Library/Logs/describe-browser/browser.log`: what the browser said lately, with the time
- `~/Library/Logs/describe-browser/crash-<time>.txt`: one for each crash
- Read only. The user can attach them to an issue at https://github.com/MorganDavid/describe-browser/issues

### Settings

- `reference/schemas/`: every setting of each JSON file.
- `reference/defaults/`: the built-in themes, and the shortcuts of the browser and of app mods. Every config has them.

## App mods

These come with the app, which keeps them up to date. One runs only if the config has a folder with its name in `mods/`: a link, or the config's own code.

- **A link** is a `mod.json` with only `"use": "core/<name>"`, and perhaps `"enabled": false`. There is no code in that folder.
- **To change one**, replace its folder with the code, as the `AGENTS.md` in it says: `rm -rf configs/<config>/mods/history && cp -R reference/app-mods/history configs/<config>/mods/history`. From then on, the app doesn't update it.
- **To go back to the app's**, or to add one: `rm -rf configs/<config>/mods/history && cp -R reference/app-mod-links/history configs/<config>/mods/history`.
- **Never rename one.** Its data, its shortcuts and other mods go by its name.

### View mods

- `find-in-page`: the box that Cmd+F opens
- `how-to-modify-browser`: the page for the user about changing the browser with an agent, in a tab at `mod://how-to-modify-browser`. Mods → Modify Your Browser… opens it. That item is always there, so keep the folder

### Data mods

- `tab-organizer`: the order, folders and sections of tabs (favorites, pinned, normal), the pinned page of each pin, names given to tabs, and pins whose tab closed. Also `copyAddressOfTabInFront`, for Cmd+Shift+C
- `history`: visited pages and closed tabs. Its query `pages` has each page once, those visited most and most lately first, for suggestions. `visits` has each visit, the last first
- `downloads`: asks where to save each file, and remembers them

### Site mods

- `ublock-origin-lite`: the ad blocker. It has no copy to read. Never change it

## Mods of the templates

Their code is in the config itself, so edit it there. Each is in `mods/` of a template in `reference/templates/`.

- `vertical-tabs`: the list of tabs, on the left, with the address above it. Only in the template with its name
- `frame-around-page`: a strip of colour on each side of the rounded page, which moves the window when dragged. Where it is beside the tabs, it resizes them instead. Only in `vertical-tabs`
- `search-box`: the box that Cmd+T opens, and also New Tab and the window without tabs. It also finds open tabs and visited pages. Only in `vertical-tabs`
- `glance` and `glance-card`: Glance. A plain click on a link that the website made to open a new tab (`target="_blank"`), or a Shift-click on any link, shows its page in a card over this one, in a tab of its own, with the `hiddenTabKind` `"glance"` and `isLeftOutOfTabLists`. A link in the card opens in the card. `glance` decides which clicks, in `link.onPressDecision`, and opens the tab there. The first decision wins, in the order of mod names, so a mod that blocks links must be named before `glance`. `glance-card` draws the card. Only in `vertical-tabs`
- `horizontal-tabs`: the tabs in one bar above the page, with the address in the tab on screen. In the template with its name, and in `windows-98` with a toolbar of pictures above it
- `new-tab`: what an empty new tab shows. In `horizontal-tabs` and `windows-98`
- `status-bar`: the bar below the page: whether the page has loaded, and where it is from. Only in `windows-98`
- `find-in-page`: in `windows-98`, a copy of the app mod that looks like Windows 98, in the place of its link
- `downloads-list`: the list of downloads, on Cmd+Shift+J. The app mod `downloads` opens it, so keep its name
- `tab-opener`: what a new tab shows, what happens when no tab is open, and whether typed text is an address or a search. Parts of `core/component-library` use it, so keep its name and its actions
- `history-page`: all visited pages, by day, in a tab at `mod://history-page`. Its “Clear…” asks, and then clears history, cookies or all website data
