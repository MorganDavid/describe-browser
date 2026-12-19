# Transcript review: the first mod, `address-bar`

Date: 12 December 2026. Reviews how an agent used the [mod-writing skill](../../.claude/skills/change-mod-writing/SKILL.md) to write its first mod, and what got in its way. Nothing in the skill, the mod or `src/` has been changed yet.

## Short answer

The skill worked for what it covers. The layout, `core/tabs` and the buttons were right first time. The agent made the mod in 4 min 41 s with no changes to Rust.

It had a hard time where the skill is silent:

1. **Text fields aren't mentioned.** The agent read gpui's Rust source to learn how they behave, and still drew a wrong conclusion.
2. **There is no cheap way to check a mod.** It wrote a Rust test of about 90 lines in a copy of this repository.
3. **"This repository" means nothing in a setup folder.** Finding the browser's code took 56 seconds.

The API also lacks two things an address bar needs: whether a tab can go back or forward, and a way to give the keyboard back to the page.

## The request

> Make an address-bar mod and put it across the top of the window. It should show the current page's address, go to what I type when I press Enter, search if it isn't an address, and have back, forward and reload buttons.

The agent ran in `/Users/morgan/change-browse-playground`, a setup folder with its own copy of the skill. It made `layout.json` and, in `mods/address-bar/`, `mod.json`, `main.js` and `address.js`.

## Where the time went

| Time | What happened |
|---|---|
| 0:00–0:07 | Loaded the skill, and searched `types/core.d.ts` for inputs |
| 0:07–1:03 | Searched the home folder for this repository: **56 s** |
| 1:03–2:20 | Read the types, then much of `src/`, gpui-shell and gpui-base |
| 2:20–3:30 | Wrote the mod and a Rust test, and built a copy of the browser from nothing (about 40 s) |
| 3:30–4:16 | Five more test runs, to fix the test and chase one failure |
| 4:16–4:42 | Tried and failed to take a screenshot, tidied up, and reported |

Half the time passed before it wrote any code. The conversation grew from about 38,000 to 108,000 tokens in that time. Roughly three quarters of what it read was Rust source, tests and planning docs, which a mod author shouldn't need.

The first reply to the finished work was **"dont bother testing for now"**. That much testing wasn't wanted.

## What went well

- **The layout was right first time**, from the skill's description of `row` and `column`.
- **All the `core/tabs` calls were right first time.** Back, forward and reload passed on the first test that ran.
- **It stayed out of Rust.** It changed only a throwaway copy, and left the open browser alone.
- **The report was honest.** It said that nobody had seen the mod on screen, and that Back and Forward can't dim.

## What made it hard

### 1. Text fields are missing from the skill

The skill shows `div`, rows and clicks. It never mentions `Input`, `InputState` or `Button`. The agent found them in `types/core.d.ts`, but the types don't say:

- whether `set_value()` is allowed in `render()`
- whether `set_value()` sends a `change` event
- when `focus` is sent
- whether Escape reaches the mod

"`render()` only reads" made the first question harder. The rule is about tabs, but reads as if it covers everything. The agent called this "the tricky part" and went to the Rust source.

[Mod language](../06-mod-language.md) already says to create text inputs in `init`. The skill doesn't.

### 2. The wrong lesson from a failing test

The first version kept a `hasDraft` flag, set by `change`. A test failed because the flag was on again after Enter. The agent concluded that `set_value()` sends `change`, and wrote that in the mod:

```js
// A "change" event can't tell us: it also comes after `set_value`.
```

**That is wrong.** I tested each case separately:

| Action | Events |
|---|---|
| `set_value()` in a click | None |
| `set_value()` in `render()` | None |
| Enter, with no `set_value()` at all | `submit`, then `change` |
| Enter, with `set_value()` in the `submit` handler | `submit`, then `change`. The text is already the new one, which made `set_value()` look guilty |

The extra `change` comes from Enter. It probably happens **only in tests**: GPUI's simulated Enter also types a newline, which a one-line field drops but still reports. From the source, a normal Enter on macOS doesn't do this. I haven't checked with a real key press.

So the "real bug" may never have affected anyone. The replacement, which compares the field's text with what the mod last wrote, is still good. Only its comment is wrong.

### 3. No cheap way to check a mod

The skill says to restart the browser and check the result. An agent can restart it but can't see it. This one:

- copied the repository, changed the fake web engine, and wrote a Rust test
- lost three runs to the test itself: one to a missing argument, two to a window that wasn't active, so `focus` was never sent
- opened a second browser on the user's screen, where `screencapture` failed with "could not create image from window"

The end-to-end tests in `src/connect_boxes.rs` can already run a mod against a fake web engine. They just can't be used from a setup folder.

### 4. "This repository" isn't there

The skill was copied into the setup folder, so "in this repository: `./run.sh`" pointed at nothing. The agent found the code by looking at running programs and searching the home folder.

The copy can also fall behind the original. They are the same today, but nothing keeps them so.

### 5. Facts and actions missing from `core/tabs`

| Missing | Kind | Effect |
|---|---|---|
| Whether a tab can go back or forward | Fact | The buttons stay lit when they do nothing. The agent reported this |
| Give the keyboard to the page | Action | After Enter, typing still goes to the address field, so Space and the arrow keys won't scroll the page. Confirmed in a test. **The agent didn't notice** |
| A shortcut that a mod can handle | Action | ⌘L can't focus the address field. The skill already says shortcuts aren't built |

WebKit already knows the first one, and [Tabs](../03-tabs.md) already plans `canGoBack`.

### 6. Smaller gaps

- **Colours:** the skill doesn't mention `cx.theme().colors`. The mod uses fixed greys, as `vertical-tabs` does.
- **Fixed bars:** the skill doesn't show the usual entry for one, `"size": 40, "resizable": false`. The agent got it right, but this is what most new bars will want.

## What to change

### In the skill

**1. Add a "Text fields and buttons" section.** I ran this example against the fake web engine. It loaded, followed the page, reloaded, and went to a typed address.

````md
## Text fields and buttons

```js
import { View } from "gpui-kit";
import { Button, h_flex, Input, InputState } from "gpui-base";
import { getShownTab, navigateTab, reloadTab } from "core/tabs";

export default class AddressField extends View {
  init() {
    this.lastUrl = "";
    this.field = InputState.new({ placeholder: "Address" });
    this.field.on("submit", () => {
      const tab = getShownTab();
      if (tab) navigateTab(tab.id, this.field.value());
    });
  }

  render(cx) {
    const tab = getShownTab();
    const url = tab?.url ?? "";
    if (url !== this.lastUrl) {
      this.lastUrl = url;
      this.field.set_value(url);
    }
    return h_flex().id("bar").size_full().items_center().px(8).gap(4)
      .child(Button.new("reload").size(28).tooltip("Reload").disabled(!tab)
        .child("↻").on_click(() => reloadTab(tab.id)))
      .child(Input.new(this.field).flex_1().h(28).px(10).bg(cx.theme().colors.muted));
  }
}
```

- Make `InputState` in `init()`, never in `render()`. Keep it on `this`.
- `set_value()` is allowed in `render()`, and sends no event. Call it only when the value has changed, or it overwrites what is being typed.
- Events are `change`, `submit` (Enter), `focus` and `blur`. Read the text with `this.field.value()`.
- Typing doesn't draw the mod again. If `render()` uses the text, call `cx.notify()` on `change`.
- To tell whether someone has typed, compare `value()` with what you last set. Don't count `change` events.
- For other keys, such as Escape, put `.on_key_down((event, cx) => …)` on an element around the `Input`.
- For colours, use `cx.theme().colors`, such as `muted` and `border`.
````

**2. Say how much checking to do.** Replace step 4 of "Change a mod" with something like:

````md
4. Check the syntax, if Node is installed: `node --input-type=module --check < main.js`.
5. Ask the user to restart the browser and look. Say that you haven't seen it. Don't open a second browser, take screenshots or write Rust tests unless they ask.
````

The syntax check works on both of this mod's files. It finds broken syntax, but not wrong method names.

**3. Say where the code is, and that it isn't needed.** Give the command with a full path, or say to ask the user for it. Add: "You don't need the browser's Rust source to write a mod. If the skill and `types/core.d.ts` don't answer a question, say which one."

**4. Make rule 1 exact:** "**`render()` never changes tabs.** Changing the mod's own state there, such as a field's text, is fine."

**5. Add a fixed bar to the layout section:**

```json
{ "column": [
  { "mod": "address-bar", "size": 40, "resizable": false },
  { "row": [ { "mod": "vertical-tabs", "size": 240 }, { "pages": true } ] }
] }
```

### In the browser

In this order:

1. **`canGoBack` and `canGoForward` on a tab.** Small: the page state, the tab and `core/tabs`.
2. **A function that gives the keyboard to the page.** Any mod with a text field needs it.
3. **A way to check a setup folder without a window**, such as `describe-browser --check --config <folder>`. It would load the layout and every mod, draw once, and print any errors. This would replace most of what the agent built for itself.
4. **Put the skill in the setup folder at every start**, as already happens with `types/core.d.ts`, with the right path to the browser in it. That fixes both the missing path and old copies.

### In the mod

- Correct the comment in `hasDraft()` in `/Users/morgan/change-browse-playground/mods/address-bar/main.js`.

### In the plan

- [Stage 7](../10-mvp.md#stage-7-finish-the-tabs-mod-sm) puts an address field in `vertical-tabs`. Decide whether this mod replaces that.
- [Stage 8](../10-mvp.md#stage-8-the-agent-test-s) tests agents on eight requests, none of which needs a text field. Add one that does.

## If you do only three things

1. Add the text field section to the skill.
2. Tell the agent to stop after a syntax check and hand over.
3. Add `canGoBack` and `canGoForward`.

## How this was reviewed

- **Transcript:** `/Users/morgan/.claude/projects/-Users-morgan-change-browse-playground/4ab416ba-0847-45bc-8628-58f95e2795c2.jsonl`. Times come from its timestamps. The agent's private reasoning is mostly blank in it, so its reasons are taken from what it said and did.
- **Claims about text fields:** tested in a throwaway copy of the browser, with the fake web engine and simulated keys.
- **Not checked:** how the mod looks, and anything that needs a real key press or a real page.
