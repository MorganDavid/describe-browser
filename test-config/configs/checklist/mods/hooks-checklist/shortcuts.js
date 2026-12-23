// The shortcuts that come from a file, and what you should see. Mods can't ask the browser
// for these yet, so this is written by hand. The test `the_listed_shortcuts_work` fails if
// it doesn't match the two files.

/** @typedef {{ key: string, name: string, does: string }} Shortcut */

/** @type {{ from: string, shortcuts: Shortcut[] }[]} */
export const SHORTCUTS = [
  {
    from: "test-config/configs/checklist/shortcuts.json",
    shortcuts: [
      { key: "cmd-t", name: "Cmd+T", does: "Opens a box to search, or to type an address for a new tab" },
      { key: "cmd-shift-j", name: "Cmd+Shift+J", does: "Opens the list of downloads" },
      { key: "cmd-l", name: "Cmd+L", does: "Selects the address, so that you can type another" },
      { key: "cmd-s", name: "Cmd+S", does: "Hides the list of tabs, or shows it again" },
      { key: "cmd-1", name: "Cmd+1", does: "Opens example.com in a new tab" },
      { key: "cmd-2", name: "Cmd+2", does: "Opens the test page, like the button above" },
      { key: "cmd-shift-b", name: "Cmd+Shift+B", does: "Hides the address bar, or shows it again" },
      { key: "cmd-j", name: "Cmd+J", does: "Gives the keyboard to the terminal, so that you can type into it" },
      { key: "cmd-]", name: "Cmd+]", does: "Doesn't go forward, because it is turned off here" },
      { key: "mouse-back", name: "Mouse: back", does: "Goes back. It is a button on the side of some mice" },
      { key: "mouse-forward", name: "Mouse: forward", does: "Goes forward" },
    ],
  },
  {
    from: "shortcuts.json of the browser",
    shortcuts: [
      { key: "cmd-f", name: "Cmd+F", does: "Opens a small box to search the page" },
      { key: "cmd-g", name: "Cmd+G", does: "Goes to the next match, if that box is open" },
      { key: "cmd-shift-g", name: "Cmd+Shift+G", does: "Goes to the previous match, if that box is open" },
      { key: "cmd-shift-t", name: "Cmd+Shift+T", does: "Reopens the last closed tab" },
      { key: "cmd-w", name: "Cmd+W", does: "Closes the tab on screen" },
      { key: "ctrl-tab", name: "Ctrl+Tab", does: "Shows the next tab in the list" },
      { key: "ctrl-shift-tab", name: "Ctrl+Shift+Tab", does: "Shows the previous tab in the list" },
      { key: "cmd-shift-l", name: "Cmd+Shift+L", does: "Opens the passwords of macOS for the login field you are in" },
      { key: "cmd-shift-c", name: "Cmd+Shift+C", does: "Copies the address of the page. Paste it somewhere to see it" },
      { key: "cmd-r", name: "Cmd+R", does: "Reloads the page" },
      { key: "cmd-=", name: "Cmd+=", does: "Makes the page larger" },
      { key: "cmd-+", name: "Cmd++", does: "Makes the page larger" },
      { key: "cmd--", name: "Cmd+-", does: "Makes the page smaller" },
      { key: "cmd-0", name: "Cmd+0", does: "Makes the page as large as the website chose" },
      { key: "cmd-[", name: "Cmd+[", does: "Goes back" },
    ],
  },
];
