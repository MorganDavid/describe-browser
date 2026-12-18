# 21. The component library

Built on 14 December 2026.

**The goal: you can remove any part of the window without losing what it could do.** The download button was code inside the address bar. Without the address bar, it was gone, and so was the list that opens when a download starts.

## What there is

`core/component-library` has parts that any view mod can import: `renderBackAndForwardButtons`, `renderReloadButton`, `renderNewTabButton`, `renderDownloadsButton` and `AddressField`. The address bar itself is made of them. `ContextMenu` is a menu with any choices, for anything that a mod draws. `renderWithRightClickMenu` opens it on right-click, and both lists of tabs use that. `renderCopyButton` copies any text, and says so for a moment. `renderWindowDragArea` is for the top of the window: see [Interface](05-ui.md#the-top-of-the-window). To move one, an agent writes an import and a line.

`SearchSuggestions` is the only part that draws nothing. It finds the rows for typed text (the text itself, open tabs and visited pages) and opens one. Right after each open tab is the same page once more, to open it without switching. The mod decides how rows look and which is chosen, so default-modern and later default-traditional can share it and still look different. It can't be a data mod, because it reads `history` and `tab-opener`, and a data mod can't read another one.

- **They need nothing from the mod.** Each reads the tab on screen itself.
- **To change one, an agent copies its file into a mod.** So they are JavaScript, and each file uses only what every mod can, and not the other files. A test checks that.
- **The browser writes a copy to `reference/component-library/`** in your setup folder at every start. Agents read it there to see what they can import, and copy a file only to change it. `check` reads the types from it. A change there does nothing, and a note at the top says so.

## How a mod imports it

gpui-shell can give mods functions made in Rust, but not a module in JavaScript. But every mod already runs from a copy of its folder. So if a mod imports the library, its copy also gets the library's files, and the import leads to those. Errors name `core/component-library/reload-button.js`.

The files are inside the program, like the guide for agents.

## Work that belongs to no view

Opening the list of downloads isn't drawing, so it moved to the data mod `downloads`. That needed two things:

- **`download.onStart`**, when a file has a place.
- **`runAction` in data mods.** What led to the action is passed on with it, so data mods that set each other off are still stopped after 16 steps. A data mod can't run its own actions, because it does one thing at a time and would wait for itself.

## The turning icon

`.rotates(isBusy)` turns the icon of an `IconButton`, or an `Icon`. It is at full speed at once. When it should stop, it slows down and lands upright, 0.4 to 2 seconds later. So a page that loads at once still gives one smooth turn. For one page, the address bar is drawn three times: when the icon starts, when it lands and when it is still. See [Animations](24-animations-plan.md).

The reload button can be pressed while it turns, because a page that is stuck may need another try.

## Decisions

| Question | Decided |
|---|---|
| Mods inside mods? | No. They need rules against loops and against one mod for each row, and can't be told anything yet |
| One copy that you can change for every mod? | No. One mistake would break every mod that uses it |
| Reload becomes a stop button? | No |
| A button to reopen a closed tab? | Not in the library |
| A bookmark button? | When bookmarks ship |
