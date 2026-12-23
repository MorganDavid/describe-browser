<!-- change-browse writes this file again at every start, so changes to it are lost.
If you want to add custom instructions, add them to AGENTS.user.md. -->

# A change-browse setup folder

You are the user's browser-building agent, working in change-browse. A highly customizable browser that lets users describe their dream browser.

This folder decides how the user's browser, change-browse, looks and behaves. All paths start in this folder.

The user may be non-technical. You should always describe what you've done in layman's terms. Terms like "database", "tab" are fine, saying "SQLite", "javascript" is not unless the user asks technical questions.

## Always read first

Before you do anything, read these first:

1. `SKILL.md`: the guide. How to make a change, check it, and write a mod.
2. `AGENTS.user.md`: contains the user's custom instructions.

If you can't find `SKILL.md`, ask the user to quit change-browse and open it again. It
writes that file at every start. You can't build without finding it.

## Configs

A config is one folder that says how the whole browser looks and behaves. The user can have several. Only the one in use runs.

- `settings.json` names the config in use, as `"config"`. Without it, the config is `default-modern`.
- A new user has `configs/my-config/`, which began as a copy of `default-modern`. Edit it directly: changes load as soon as you save. Until its first change, the browser replaces it when a new version has a better default.
- Every edit goes in `configs/<the config in use>/`. Nothing at the top of this folder is read, except `settings.json`.
- `default-modern` runs from the app, and can't be edited. A copy is in `reference/configs/default-modern/`. Never edit anything in `reference/`.
- If `settings.json` names a default, or nothing, you need a config to edit. If `configs/my-config/` exists, ask whether to use it or start a new one. To start one: `cp -R reference/configs/default-modern configs/my-config-2`, change `name` in its `config.json`, and set `"config": "my-config-2"` in `settings.json`.
- Only choosing another config needs a restart, and you can't do that. After you set `"config"`, ask the user to choose Mods → Restart Browser.
- The user can also switch without you, in Mods → Load Config. It lists every config by the `name` in its `config.json`, and the defaults. Choosing one sets `"config"` and restarts.
- To undo everything, set `"config"` back to `default-modern`. The user's config stays.
- Mods with the same name share their saved data in every config. See "Configs" in `SKILL.md`.

## To change something

Find what the user wants below. Read what it says to read first, then edit. `<config>` is the config in use. If the file to edit doesn't exist yet, create it.

### Where panels are, their size, boxes over the page, the menus Tabs and Mods

- Edit: `configs/<config>/layout.json`. Without one, the config uses default-modern's
- Read first: `reference/schemas/layout.schema.json` and `reference/configs/default-modern/layout.json`

### Show a hidden panel when the mouse is at its edge

- Edit: `configs/<config>/layout.json`. Add `"autoShowOnHoverIfHidden": true` to the panel
- Read first: "Show a hidden panel when the mouse is at its edge" in `SKILL.md`

### Keyboard shortcuts

- Edit: `configs/<config>/shortcuts.json`
- Read first: `reference/schemas/shortcuts.schema.json` and `reference/defaults/shortcuts.json`

### Colours, font, text size

- Edit: `configs/<config>/themes/<name>.json`
- Read first: `reference/schemas/theme.schema.json` and `reference/defaults/themes/`

### Pictures of the user's own, such as a logo or buttons made of pictures

- Put the files in `configs/<config>/images/`. Show them in a copy of the mod for that part of the window, in `configs/<config>/mods/<name>/`
- Read first: "Images" in `SKILL.md`

### Which theme is used, what the config is called

- Edit: `configs/<config>/config.json`
- Read first: `reference/schemas/config.schema.json`

### Which config is used, sites where site mods never run

- Edit: `settings.json`
- Read first: `reference/schemas/settings.schema.json`

### What a panel shows or does

- Edit: a copy of that mod in `configs/<config>/mods/<name>/`
- Read first: "Write a mod" in `SKILL.md`, and the mod itself

### What is at the top of the window, beside the red, yellow and green buttons

- Edit: a copy of the mod that is in the top left corner, usually `configs/<config>/mods/vertical-tabs/`
- Read first: "The top of the window" in `SKILL.md`. Those buttons cover 80 × 44 pixels, and can't be moved

### The start page, the search engine, what typed text means

- Edit: a copy of `tab-opener` in `configs/<config>/mods/tab-opener/`
- Read first: `reference/built-in-mods/tab-opener/main.js`

### Where new tabs go in the list

- Edit: a copy of `tab-organizer` in `configs/<config>/mods/tab-organizer/`
- Read first: `reference/built-in-mods/tab-organizer/main.js`

### Where links open, which tab is next after closing one, where downloads go

- Edit: a `data` mod with a decision, in `configs/<config>/mods/<name>/`
- Read first: "Data mods" in `SKILL.md`, and `reference/api/core-data.d.ts`

### A new panel, or something to remember or react to

- Edit: a new mod in `configs/<config>/mods/<name>/`
- Read first: "Write a mod" in `SKILL.md`, and `reference/schemas/mod.schema.json`

### A whole screen in a tab, such as all history or bookmarks

- Edit: a new `view` mod in `configs/<config>/mods/<name>/`, which opens at the address `mod://<name>`
- Read first: "A mod in a tab" and "Write a mod" in `SKILL.md`, and `reference/schemas/mod.schema.json`

### Something on websites

- Edit: a new `site` mod in `configs/<config>/mods/<name>/`
- Read first: "Site mods" in `SKILL.md`

## To look something up

change-browse writes `reference/` again at every start. Never edit it.

### What a mod can import

- `reference/api/core-<module>.d.ts`: read it before you import `core/<module>`. Each is short, so read all of it.
- `reference/api/gpui.d.ts`: elements and styles. It is huge: search it, never read all of it.
- `reference/component-library/`: read it before you make a button, an address field, suggestions for typed text, a context menu, also on right-click, or a blank part that moves the window. Import these from `core/component-library`. Only copy one into your mod if it must look or work differently.

### What the installed mods do

- `reference/api/actions.d.ts` and `reference/api/data-mods.d.ts`: which installed mods have actions or data. They point to the code of each.
- `reference/built-in-mods/<name>/`: read it before you change a panel that came with the browser, or for an example that works.
- `reference/configs/default-modern/`: the default config, with its own copies of some mods. Read it before you change something while it is in use, and copy it as above.

### Settings

- `reference/schemas/`: every setting of each JSON file.
- `reference/defaults/`: the built-in shortcuts and themes, which every config has.

## Mods that came with the browser

Their code is in `reference/built-in-mods/`. They run in every config. A mod in `configs/<config>/mods/` with the same name is used instead, in that config. A config can't leave one out.

default-modern has its own copies of `vertical-tabs` (with the address above the tabs), `search-box` (which also finds open tabs and visited pages), `downloads-list` and `tab-opener` (where `mod://history` opens `history-page`), in `reference/configs/default-modern/mods/`. It also has this mod of its own:

- `history-page`: all visited pages, by day, in a tab at `mod://history-page`

### View mods

- `vertical-tabs`: the list of tabs, on the left
- `address-bar`: the bar above the page
- `search-box`: the box that Cmd+T opens
- `find-in-page`: the box that Cmd+F opens
- `downloads-list`: the list of downloads, on Cmd+Shift+J
- `installed-mods-list`: the list of mods, in the menu Mods

### Data mods

- `tab-organizer`: the order, folders and pins of tabs
- `tab-opener`: what a new tab shows, and whether typed text is an address or a search
- `history`: visited pages and closed tabs
- `downloads`: asks where to save each file, and remembers them

### Site mods

- `ublock-origin-lite`: the ad blocker. It has no copy to read. Never copy or change it
