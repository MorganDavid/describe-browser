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

## To change something

Find what the user wants below. Read what it says to read first, then edit. If the file to edit
doesn't exist yet, create it.

### Where panels are, their size, boxes over the page, the menus Tabs and Mods

- Edit: `layout.json`
- Read first: `reference/schemas/layout.schema.json`

### Keyboard shortcuts

- Edit: `shortcuts.json`
- Read first: `reference/schemas/shortcuts.schema.json` and `reference/defaults/shortcuts.json`

### Colours, font, text size

- Edit: `themes/<name>.json`
- Read first: `reference/schemas/theme.schema.json` and `reference/defaults/themes/`

### Which theme is used, sites where site mods never run

- Edit: `settings.json`
- Read first: `reference/schemas/settings.schema.json`

### What a panel shows or does

- Edit: a copy of that mod in `mods/<name>/`
- Read first: "Write a mod" in `SKILL.md`, and the mod itself

### What is at the top of the window, beside the red, yellow and green buttons

- Edit: a copy of the mod that is in the top left corner, usually `mods/vertical-tabs/`
- Read first: "The top of the window" in `SKILL.md`. Those buttons cover 80 × 44 pixels, and can't be moved

### The start page, the search engine, what typed text means

- Edit: a copy of `tab-opener` in `mods/tab-opener/`
- Read first: `reference/built-in-mods/tab-opener/main.js`

### Where new tabs go in the list

- Edit: a copy of `tab-organizer` in `mods/tab-organizer/`
- Read first: `reference/built-in-mods/tab-organizer/main.js`

### Where links open, which tab is next after closing one, where downloads go

- Edit: a `data` mod with a decision, in `mods/<name>/`
- Read first: "Data mods" in `SKILL.md`, and `reference/api/core-data.d.ts`

### A new panel, or something to remember or react to

- Edit: a new mod in `mods/<name>/`
- Read first: "Write a mod" in `SKILL.md`, and `reference/schemas/mod.schema.json`

### A whole screen in a tab, such as all history or bookmarks

- Edit: a new `view` mod in `mods/<name>/`, which opens at the address `mod://<name>`
- Read first: "A mod in a tab" and "Write a mod" in `SKILL.md`, and `reference/schemas/mod.schema.json`

### Something on websites

- Edit: a new `site` mod in `mods/<name>/`
- Read first: "Site mods" in `SKILL.md`

## To look something up

change-browse writes `reference/` again at every start. Never edit it.

### What a mod can import

- `reference/api/core-<module>.d.ts`: read it before you import `core/<module>`. Each is short, so read all of it.
- `reference/api/gpui.d.ts`: elements and styles. It is huge: search it, never read all of it.
- `reference/component-library/`: read it before you make a button, an address field or a blank part that moves the window. Import these from `core/component-library`. Only copy one into your mod if it must look or work differently.

### What the installed mods do

- `reference/api/actions.d.ts` and `reference/api/data-mods.d.ts`: which installed mods have actions or data. They point to the code of each.
- `reference/built-in-mods/<name>/`: read it before you change a panel that came with the browser, or for an example that works.

### Settings

- `reference/schemas/`: every setting of each JSON file.
- `reference/defaults/`: what the browser does without your files.

## Mods that came with the browser

Their code is in `reference/built-in-mods/`. A mod in `mods/` with the same name is used instead.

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
