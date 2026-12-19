# 15. Shortcuts: plan

Written on 13 December 2026. Steps 1 and 2 are built. It replaces [the short section in the hooks plan](12-hooks-plan.md#later-shortcuts), and keeps what was decided there. The [open decisions](#decisions) are yours.

**The goal: any key can run any action.** You tell your agent "when I press Cmd+Shift+T, open the last closed tab", it adds one line to a file, and the key works as soon as the file is saved.

## Progress

| Step | Size | Status |
|---|---|---|
| 1. [Shortcuts from a file](#step-1-shortcuts-from-a-file-m) | M | Built |
| 2. [Actions of view mods, and Cmd+L](#step-2-actions-of-view-mods-and-cmdl-m) | M | Built |
| Later: [a list of shortcuts, Cmd+P, and a window to change them](#later) | | Not planned in detail. Step 1 makes room for them |

## What you write

`shortcuts.json`, in your setup folder beside `layout.json`:

```json
{
  "cmd-shift-t": "history.reopenLastClosedTab",
  "cmd-1": { "action": "tab-opener.openTypedText", "arguments": { "text": "github.com" } },
  "cmd-r": null
}
```

- **A key on the left, an action on the right.** `null` turns a key off, and the page gets it.
- **Yours lists only what you change.** The browser ships the rest in a `shortcuts.json` of its own.
- **Some actions need to be told something**, such as which text to open. The longer form does that, so really any action can have a key.
- **Mods never name keys.** They only offer actions, so a new mod can't take a key without you knowing.

The example needs no new code in a mod: `history` already remembers the last 100 closed tabs, also after a restart.

### The shipped file

| Key | Action | Who does it |
|---|---|---|
| Cmd+T | `search-box.openFloatingPanel` | Mod. It asks what to open. At first this was `tab-opener.openNewTab`, which opens your start page |
| Ctrl+Tab, Ctrl+Shift+Tab | `tab-organizer.showNextTab`, `showPreviousTab` | Mod, **new**. In the order you see, not the order of opening |
| Cmd+W | `browser.closeShownTab` | Browser |
| Cmd+[, Cmd+] | `browser.goBack`, `browser.goForward` | Browser |
| The back and forward buttons on the side of a mouse, `mouse-back` and `mouse-forward` | `browser.goBack`, `browser.goForward` | Browser |
| Cmd+R | `browser.reloadPage` | Browser |
| Cmd+=, Cmd++, Cmd+-, Cmd+0 | `browser.zoomIn`, `browser.zoomOut`, `browser.resetZoom` | Browser. They change only the page, and only in that tab |
| Cmd+Shift+L | `browser.openNativePasswordManager` | Browser. See [plan 27](27-passwords-without-apples-approval-plan.md) |
| Cmd+S | `vertical-tabs.showOrHidePanel` | Browser, for every mod in a row or column. Pages don't get Cmd+S, unless you turn it off |
| Cmd+Shift+T | `history.reopenLastClosedTab` | Mod. [To decide](#decisions): ship it, or leave it out |

Ctrl+Tab also visits tabs in a closed folder, because `tab-organizer` doesn't know which folders a view shows as closed.

## What an action is

| Kind | Example | Today |
|---|---|---|
| Of the browser | `browser.closeShownTab` | **New**, but only a few: for tabs, going back and forward, reloading, and zoom. They need no mod, so you can always close a tab and go back |
| Of a data mod, shipped or yours | `history.reopenLastClosedTab` | Exists: everything under `actions` |
| Of a view mod, shipped or yours | `address-bar.focusAddressField` | Doesn't exist. [Step 2](#step-2-actions-of-view-mods-and-cmdl-m) |

The name is always the mod's folder, a dot, and the action. So no mod may be called `browser`.

**One limit stays:** a data mod can't run the actions of another. "Pin this tab" on a key needs an action in `tab-organizer` that looks up the shown tab itself, so your agent copies that mod and adds one.

### Do we need a more structured definition now?

**Suggestion: not yet, but keep one list of all actions from the start.** Cmd+P will need more about each action than its name. But it can be added later without changing any mod:

| | Now | With Cmd+P |
|---|---|---|
| In a mod | `openNewTab() { … }` | The same, or `openNewTab: { title: "New tab", run() { … } }` |
| Title | From the name: "Open new tab" | Its own, if it has one |
| Can it run by itself? | Yes, if the function has no required argument | The same, or it says what to ask you for |

Nothing uses a title or an icon before Cmd+P, so we would be guessing. One thing to settle then: `history.forget` without arguments deletes **all** history. On a key you chose it yourself, but Cmd+P would offer it to anyone who types "for". So an action must be able to hide, or to ask first.

## How it works

```mermaid
flowchart LR
    file["shortcuts.json: shipped and yours"] --> reload["Live reload"]
    reload -->|"text"| shortcuts["Shortcuts (new)"]
    key["You press a key"] --> shortcuts
    shortcuts -->|"run history.reopenLastClosedTab"| actions["Actions (new)"]
    actions -->|"browser.…"| browser["Browser"]
    actions -->|"everything else"| datamods["Data mods"]
    shortcuts -->|"mistakes"| problems["Problem list"]
```

- **Shortcuts** (`src/shortcuts.rs`) is the only box that knows keys. It reads both files, and owns the key bindings.
- **Actions** (`src/actions.rs`) is the only box that knows every action: its name, whether it needs arguments, and who runs it. It knows no keys. Later, Cmd+P asks this box.

| Box | What changes at its edge |
|---|---|
| Layout | **Loses** the seven shortcuts, the address for Cmd+T, and reading tabs for them |
| Data mods | Also says which actions are offered, and which of those need arguments |
| Mod finder, live reload | Also read `shortcuts.json`, and notice when it changes |
| Browser | Nothing new. Its four actions use the requests it has |
| Problem list | Can hold problems about shortcuts |

## Rules

| | Rule |
|---|---|
| **Pages** | A page never sees a key that has a shortcut |
| **Text fields** | A shortcut also wins while you type in the address bar. So it needs Cmd or Ctrl, or is a key from F1 up. Plain letters, and Option with a letter, are for typing |
| **The side buttons of a mouse** | `mouse-back` and `mouse-forward` work like keys, wherever the pointer is. With a key held down, the page gets the press. Other mouse buttons can't have a shortcut |
| **Keys you can't use** | Cmd+Q, and cut, copy, paste and select all |
| **Not now** | Two keys in a row, such as Cmd+K then S, and shortcuts that work in other apps or only in one place |
| **A wrong line** | Is skipped, and the others work. The shipped line for that key stays |
| **A file that isn't JSON** | What worked before stays. At the start, the shipped file is used |
| **The same key twice**, such as `cmd-shift-t` and `shift-cmd-t` | An error that shows both |
| **An action that doesn't exist** | An error that lists the ones that mod has. Checked again when a mod changes |
| **An action that fails** | The window says which key and why, until it works or you save the file |
| **Closing quickly** | Every shortcut first ends the short wait for the next tab, as today. Otherwise a fast second Cmd+W is lost |
| **Your mods are broken** | **Restart Without Your Mods** ignores your `shortcuts.json` too |

Mistakes are shown at the top of the window and by `describe-browser config-problems`, with the file and the key.

## Steps

### Step 1: shortcuts from a file (M)

- The two new boxes, the shipped `shortcuts.json`, and the four actions of the browser.
- `showNextTab` and `showPreviousTab` in `tab-organizer`.
- Remove the shortcuts and `START_URL` from `src/layout.rs`. Its tests that press keys then ask the browser directly.
- `run.sh` copies the new file into the app.
- The [guide for mods](../.claude/skills/change-mod-writing/SKILL.md) explains the file, with the request above as its example. It is how your agent knows.
- Update [the map](architecture.html), and the old descriptions in [Interface](05-ui.md#overlays-focus-and-shortcuts), which still say `settings.json`.

Checklist steps in `test-config/`, each with a test of the same name:

| Step | You see |
|---|---|
| `add_a_shortcut_of_your_own` | A new line works when you save it, while a page has the keyboard |
| `turn_a_shortcut_off` | With `"cmd-r": null`, Cmd+R no longer reloads |
| `switch_tabs_in_the_order_you_see` | After dragging a tab, Ctrl+Tab follows the list |
| `a_wrong_shortcut_is_explained` | A misspelled action is named at the top, and other keys still work |

**Done when** those work, `src/layout.rs` knows no keys, and an agent that has only a setup folder and the guide does the Cmd+Shift+T request in one try. Tests use a fake web page, so try the first step by hand on a real one.

### Step 2: actions of view mods, and Cmd+L (M)

Some actions belong to what you see: putting the cursor in the address bar, or renaming a folder. View mods can't offer any today.

```js
export default class AddressBar extends View {
  actions = {
    focusAddressField: () => { this.field.focus(); this.field.select_all(); },
  };
}
```

- `focus()` for `TextFieldState`, a few lines in `src/styled_components_for_mods/inputs.rs`.
- The mod runtime tells which actions a view offers, and hands them over. Rust can't call JavaScript, so the view waits for its next request, as data mods do. **Try this first**, also across a reload.
- Not on screen: an error says so. (Since then, a hidden panel is shown first, and a closed floating one is only a line in the terminal.) In two panels: the first in `layout.json` gets it.
- Cmd+L in the shipped file, and the checklist step `jump_to_the_address_bar`.

**Done when** Cmd+L selects the address while a page has the keyboard, and your own view mod can have a shortcut too.

### Actions from view mods

**Built on 14 December 2026.** A view mod runs any action by the name that it has here, with `runAction("vertical-tabs.hidePanel")` from `core/actions`. It replaced `runDataModAction`, which could only reach data mods. Since [the component library](21-component-library.md), data mods have it too.

| Question | Decision |
|---|---|
| Who can use it? | View mods. A data mod never uses another mod, and site mods can't reach the core |
| Is it typed? | Yes. The browser lists what every mod exports in `reference/api/actions.d.ts`, so names, arguments and results come from the mods themselves |
| Do functions such as `openTab` become actions? | No. They work on any tab, and data mods need them too. What you would put on a key is an action |
| What about two views that run each other's actions without end? | Nothing in the design can rule that out. So a mod may run 100 actions in a second, and is named in an error after that. Following the chain isn't possible, because a view that has waited no longer knows what it was asked |

## Later

Each needs its own requirements first.

| | What step 1 gives it | What is missing |
|---|---|---|
| **A list of shortcuts**, drawn by a mod | Actions knows every action, and Shortcuts every key | A function for view mods, such as `getActions()`: name, title and keys of each. Small |
| **Cmd+P**: search every action | The same list, and one way to run any of them | `getActions()`, the [structured definition](#do-we-need-a-more-structured-definition-now), and a panel above the page, which [isn't built](12-hooks-plan.md#later-what-mods-can-ask-for). The fuzzy search itself is a mod |
| **A window to change shortcuts** | One line for each key, so a program can change one | A request that writes `shortcuts.json`. Until now the browser never changes your files |

## What we tested

In a copy of the code, with the fake web engine:

| Question | Answer |
|---|---|
| Can key bindings be replaced while the browser runs? | **Yes.** GPUI can only clear them all, so keep the others and put them back. Old keys stop, new ones work, and none are lost |
| Does focusing a text field need a patch of gpui-shell? | **No.** The text field is our own now, and `focus()` worked, also after waiting for an action |
| Can we tell whether an action needs arguments? | **Yes**, from the function: `({ id }) => …` does, and `({ id } = {}) => …` doesn't |
| Does GPUI notice a misspelled key? | **No.** It accepts `cmd-pagedwn` and `cmd+t` as keys. So Shortcuts needs its own list of names |

**Read in GPUI's source, not tried on a real page:** one reservation for each page covers every shortcut, because it looks at the kind of action and not at the key.

**A known gap:** gpui-shell lets a mod bind keys itself, with `cx.bind_keys`. From the source, such a mod could let a page get one of your shortcuts first. The guide should forbid it. Blocking it can wait until mods come from people you don't know.

## What building it showed

| Found | So |
|---|---|
| gpui-shell can't call a view from Rust, and runs only files in the mod's own folder | View mods now run from a copy too, like data mods, with a small file beside it that waits for requests. Errors still name your files |
| macOS reports Cmd+Shift+[ as `cmd-{`, without Shift | `cmd-shift-[` would never work, so it is refused, and the error says what to write |
| Cmd+T belonged to `tab-opener` at first. Since then, it opens `search-box` | If your own copy of `tab-opener` has no `openTypedText`, the box stays open and says why |
| Keys don't wait for each other | An action that never ends doesn't hold up Cmd+W |
| An action is the first step when mods set each other off | The limit of 16 counts it |

## Decisions

| Question | Suggestion |
|---|---|
| One central file, `shortcuts.json`, and mods never name keys? | **Decided** in the [hooks plan](12-hooks-plan.md#later-shortcuts) |
| Is step 2, actions of view mods, part of this? | **Yes, after step 1.** Without it, "any action" leaves out everything that a view does, such as Cmd+L |
| Do we define actions in a structured way now? | **No, with Cmd+P.** It can be added without changing any mod |
| Does Cmd+Shift+T ship with the browser? | **Yes.** Every browser has it, and [Core mods](07-core-mods.md) lists it as usual |
