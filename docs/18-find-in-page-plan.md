# 18. Find in page: plan

Written on 14 December 2026. Nothing is built yet, but everything is [decided](#decisions). Build step 3 first, then 1 and 4, and let the user try each one before the next.

**The goal: Cmd+F opens a small box, and every match on the page lights up while you type.** The box is an ordinary view mod that you can replace. Finding, highlighting and scrolling are three functions of the browser that any mod can use.

## Who does what

| Part | Who | Why |
|---|---|---|
| The box: the text field, "3 of 12", next and previous | **A view mod**, `find-in-page` | You can change or replace it |
| Finding, highlighting and scrolling | **The browser**, with a script of its own in the page | Works on every site, and once for all mods |
| Cmd+F | A line in `shortcuts.json` | Like every key |

**It isn't a site mod**, for three reasons:

- It would need access to every site, including your bank. Then it could also read what you type there.
- It can't talk to the box, because site mods can't talk to other mods.
- It wouldn't run on the sites in `neverOn`, and you want to search those too.

The browser already has a small script in every page that reads icon links, so this is nothing new.

## What a mod writes

```js
import { findInPage, highlightRanges, scrollToRange } from "core/page";

// When you type:
search(cx, tab, text) {
  const thisSearch = ++this.latestSearch; // Starts at 0, in init().
  cx.spawn(async (cx) => {
    await cx.sleep(text.length < 3 ? 200 : 80); // Wait until you stop typing.
    if (thisSearch !== this.latestSearch) return;
    const { count, matches } = await findInPage({ tabId: tab.id, text });
    if (thisSearch !== this.latestSearch) return; // You typed on.
    this.count = count;
    this.matches = matches;
    // [{ range: { start: 1042, end: 1048, text: "needle" }, before: "some hay and a ", after: " in here" }, …]
    highlightRanges({
      tabId: tab.id,
      highlightName: "all matches",
      ranges: matches.map((match) => match.range),
      themeColor: "highlight",
    });
    this.showMatch(tab, 0);
    cx.notify();
  });
}

// When you press Enter, or click a result in a list:
showMatch(tab, index) {
  this.current = index;
  const range = this.matches[index]?.range;
  highlightRanges({
    tabId: tab.id,
    highlightName: "the match you are on",
    ranges: range ? [range] : [],
    themeColor: "highlight_strong",
  });
  if (range) scrollToRange({ tabId: tab.id, range });
}
```

**Finding and highlighting don't know about each other.** Each of the three functions does one thing, and a mod combines them:

| Function | Does |
|---|---|
| `findInPage({ tabId, text, … })` | Returns the matches. It changes nothing on the page |
| `highlightRanges({ tabId, highlightName, ranges, themeColor })` | Colours these ranges. It replaces what this mod coloured under the same `highlightName`, so an empty list removes it |
| `scrollToRange({ tabId, range })` | Brings a range into view |

**Each takes one object with clear names**, like the actions of data mods, so you can read a call without looking up the order.

So other mods can colour text that no search found: words you are learning, the sentence that is read aloud, or what an AI tool says is important.

### Ranges

**A range is plain data**: where it starts and ends in the text of the page, and the text itself. A mod can keep it, save it or make one.

- **The page may have changed since.** If that text isn't at that place any more, the range is skipped, so the wrong words never light up.
- In step 2, a range also says which frame it is in.

### Highlights

- **`highlightName` is any text that the mod chooses.** It is only there to replace or remove that highlight later.
- **They belong to the mod.** Two mods can use the same name without removing each other's.
- **Those of a view mod go away when it closes or reloads**, also if it is broken. Those of a data mod stay until it removes them. All go when the tab loads another page.
- **`themeColor` is the name of a theme colour.** There are two new ones: `highlight`, which is the default, and `highlight_strong`, for the one that should stand out. A theme without them gets those of the shipped theme.
- If two overlap, the one that was set last is on top.

### Finding

- **Options**, which can all be left out: `matchCase`, `wholeWords`, `ignoreAccents`, `limit`, and `pattern`, which reads the text as a regular expression.
- **Each match has the text around it**, about 60 characters on each side. So a mod can show a list of results.
- **`matches` has the first 1,000**, so that a large page stays fast. `count` is always the full number. Only what is in `matches` can be coloured, so a mod that wants more sets `limit`.
- **The result is a copy from that moment.** If the page changes, the mod searches again.
- **The text comes from a website**, so a mod shows it as plain text and never runs it or follows what it says.

### In the mod `find-in-page`

- **It waits until you stop typing**, 80 milliseconds, or 200 for one or two letters, because those have the most matches. Enter searches at once. This is in the mod and not in `findInPage`, so you can change it, and a mod that searches once never waits.
- **An empty field** removes the highlights at once.

### Next and previous

They are ordinary [actions of the view mod](15-shortcuts-plan.md), so you can give them other keys. In the shipped `shortcuts.json`:

```json
"cmd-f": "find-in-page.openFloatingPanel",
"cmd-g": "find-in-page.showNextMatch",
"cmd-shift-g": "find-in-page.showPreviousMatch"
```

```js
actions = {
  showNextMatch: () => this.moveBy(1),
  showPreviousMatch: () => this.moveBy(-1),
};
```

- **The arrows, Enter and Shift+Enter in the box do the same.** After the last match comes the first.
- **They also work while you type in the page**, as long as the box is open.
- **With the box closed, the keys do nothing.** Today that is an error in the window. Instead, the terminal gets one line: `cmd-g was pressed, but "find-in-page" isn't on screen, so nothing happened`. This is for every shortcut of a view mod that is in `layout.json` but not on screen. If the mod isn't in `layout.json` at all, it stays an error, because then the shortcut can never work.
- **Not now: shortcuts that only exist in some situations**, such as while a box is open. Until then, the page doesn't get the key either.

## How highlighting works

The script turns the ranges of a mod into places in the page, and gives them to WebKit as a [custom highlight](https://developer.mozilla.org/en-US/docs/Web/API/CSS_Custom_Highlight_API). WebKit then paints them. The page's own content doesn't change, so nothing in the website can break.

Tested on 14 December 2026, in a `WKWebView` on macOS 27.2, with a script in a world of its own:

| Question | Answer |
|---|---|
| Does it work without changing the page? | Yes. The content was exactly as long as before |
| How fast is it? | About 21 ms for 50,000 matches in a page of 2 MB |
| Does it work on sites with strict rules for styles? | Yes, with `document.adoptedStyleSheets`. A `<style>` element is blocked there |

**Why not WebKit's own `findString`?** It only says whether there is a match, and selects that one. It can't count, or highlight all of them.

## What to expect

| | |
|---|---|
| **A word in two parts**, such as `<b>nee</b>dle` | Must be found. The test above didn't, so the script has to join the text of neighbours |
| **Hidden text** | Is skipped, so that "next" never leads nowhere |
| **Frames**, such as comments of another website | Each gets its own search, and the browser adds the numbers. Step 2 |
| **Pages that change**, such as a chat | The numbers are from the moment of the search. The box searches again when you press Enter and the page has changed. Step 2 |
| **Google Docs, and other sites that draw their own text** | Won't work. They have a search of their own, on the same key |
| **PDFs** | To test. Perhaps only `findString` works there |

**A website can notice a search**: it can see that there is a highlight, and perhaps which words. Other browsers hide that. I think it is acceptable, because the website already has the text, but it does learn what you looked for.

## The box needs a new kind of place

A floating panel is always in the middle today. It blocks the page, and a click outside closes it. That is right for Cmd+T, but wrong for Cmd+F: you want to see the matches, scroll and click while the box is open.

**So each line in `floating` gets a `position`**: `center`, `topLeft`, `topRight`, `bottomLeft` or `bottomRight`. Without one it is `center`, so every layout of today still works. The whole shipped `layout.json` would be:

```json
{
  "row": [
    { "mod": "vertical-tabs", "size": 240 },
    { "column": [
      { "mod": "address-bar", "size": 44, "min": 32, "max": 80 },
      { "pages": true }
    ] }
  ],
  "floating": [
    { "mod": "search-box", "position": "center", "frameless": true },
    { "mod": "installed-mods-list", "position": "center", "width": 480, "height": 640 },
    { "mod": "find-in-page", "position": "topRight", "frameless": true, "closeOnClickOutside": false }
  ],
  "menu": {
    "tabs": [
      { "title": "New Tab", "action": "tab-opener.openNewTab" },
      { "title": "Close Tab", "action": "browser.closeShownTab" },
      { "title": "Reopen Closed Tab", "action": "history.reopenLastClosedTab" }
    ],
    "mods": [
      { "title": "Show All Mods…", "action": "installed-mods-list.openFloatingPanel" }
    ]
  }
}
```

**The position only says where.** The middle is that of the window, as today. A corner is that of the page, 12 from its edges, so it never covers the tabs or the address bar.

### A click outside

**`closeOnClickOutside` says whether the panel goes away when you click beside it.** Without it, it is `true`, as today.

| | `true`, such as `search-box` | `false`, such as `find-in-page` |
|---|---|---|
| **Is for** | Asking one thing, then going away | Staying beside what you do |
| **A click outside** | Closes it, and does nothing else, so it can't press a link | Goes to the page, and the panel stays |
| **The page behind it** | Blocked | You can click, scroll and type in it |
| **Escape** | Closes it | Closes it while it has the keyboard. Otherwise the page gets Escape |
| **Its action again**, such as Cmd+F | Gives it the keyboard | The same |
| **How many** | One. Another one replaces it | One in each position. Another one there replaces it |

- **A mod doesn't know where it is.** You can move any of them by changing one word.
- A panel that closes on a click outside is drawn over those that stay. They are still there afterwards.
- A page smaller than the panel makes the panel smaller.
- A panel that stays is also there when you show another tab. `find-in-page` then searches in that one.
- A small music player or a list of downloads could use a corner too.

### Frameless

Today the browser draws a frame around every floating panel: a bar with the title and ×, a border, a shadow and a background. **With `"frameless": true` it draws nothing, and everything you see is the mod's.** This works in every position.

| | With a frame, as today | `"frameless": true` |
|---|---|---|
| **Title, ×, border, shadow, background** | The browser | The mod, or nobody |
| **Width and height** | `layout.json`, as today | [The mod](#the-size) |
| **Closing it** | ×, Escape, or the mod | Escape, or the mod, with `closeFloatingPanel()` |
| **Good for** | Lists and settings, which then all look the same | `search-box`, which has no × in Arc, and `find-in-page` |

- **A broken mod can't trap you.** If a frameless mod has an error, the browser draws the usual frame around the panel, with the error and a ×, 440 wide.
- **A click outside** does the same with and without a frame.
- `find-in-page` and `search-box` draw a box with round corners and a shadow themselves, in theme colours. The shadow may go beyond the panel's edge.

**What `find-in-page` draws**, in one row like in Chrome: the text field without a border, `1/12`, a thin line, and three buttons: up, down and ×.

```text
╭───────────────────────────────────────╮
│ redraw mods       1/12  │  ︿  ﹀  ✕  │
╰───────────────────────────────────────╯
```

### The size

**A frameless panel has no size of its own. It is exactly as large as what the mod draws.** So the two can't differ, and a click beside the box is always a click outside. `layout.json` has no `width` or `height` for it, and `check` says so if it does.

```js
render() {
  return h_flex().id("find").w("24rem").p(10).gap(4)   // This is the panel.
    .bg(theme.background).rounded(12).shadow_xl()
    .child(TextField.new(this.field).flex_1())
    .child(`${this.current + 1}/${this.count}`);
}
```

**Tried on 14 December 2026**, in a copy of the browser, with real clicks of macOS on a real page:

| Question | Answer |
|---|---|
| Is the panel as large as the box you see? | Yes, exactly, also when it grows or has no width. Two ways to write a mod went wrong, see below |
| A box in a corner that stays: who gets a click beside it? | The page, from the first pixel beside it |
| And a click in the box? | Only the mod |
| `closeOnClickOutside`: what does a click beside it do? | It closes the box, and the page doesn't hear it |

**What went wrong:** one mod had an invisible margin of 50 around its box. The panel was then 50 larger on each side, and a click there did nothing. The other was larger than the window, see the end of this section.

**Why not a fixed size in `layout.json`, which the mod fills?** It was tried too. Two lines of text needed 77, but the file said 60, so they were cut off. With a larger font they needed 99. The file can't know that, and whoever changes the mod would have to change the file as well.

**What the skill has to say**, because it is all that an agent can get wrong:

1. **What `render()` returns is the box you see, with nothing around it.** Any empty space around it, from a margin or an outer `div` with padding, still belongs to the panel. It is invisible, but it catches clicks: they don't close the panel, and they don't reach the page. The browser already keeps the box away from the edges, so use `position` to place it. A shadow is fine, because it takes no space.
2. Give it a width, in `rem`, so that it grows with the font. Without one, it is as wide as its text, and a text field is tiny. Leave the height out.
3. A long list gets a `max_h` and scrolls.

**`check` also warns** if the outermost element of a frameless mod has no background, because that is how the mistake with the margin looks. gpui-shell can describe what a mod draws, but this warning hasn't been tried.

**Still to solve in step 3:** a box that is wider than the window. The panel stops at the window, but the mod's box went on.

## Steps

| Step | Size | Done when |
|---|---|---|
| 1. `core/page`, with its three functions and theme colours, for the main page | M | A test in real WebKit finds, highlights and returns the matches, also with strict rules for styles |
| 2. Frames, and pages that change | M | A match in a frame of another site is counted |
| 3. `position`, `frameless` and `closeOnClickOutside` for floating panels, also in the skill | M | You can click a link while a panel is open in a corner, nothing is cut off with a font twice as large, and a broken frameless mod can be closed. `search-box` is frameless too |
| 4. The mod `find-in-page`, and Cmd+F, Cmd+G and Cmd+Shift+G | M | The steps in `test-config/` work, typing a word quickly searches once, and Cmd+G with the box closed shows no error |

Steps 1, 3 and 4 give a useful Cmd+F. Step 2 can follow.

**Boxes that change:** the web engine (finds, highlights and scrolls), the browser (which page belongs to the tab), the theme (two colours), the core API (`core/page`, and which mod a highlight belongs to), the layout (step 3), and the shortcuts and actions (a key for a mod that isn't on screen is ignored, step 4).

## More powerful search, later

The same function can grow without changing any mod, such as to search all open tabs.

**Can a mod replace the searching itself? Yes, with one more small function**, `getPageText({ tabId })`. The mod then finds what it likes in that text, such as by meaning or with typing mistakes, makes the ranges, and colours them with `highlightRanges`. It needs no code in the page and no site mod. It isn't in the steps above, because Cmd+F doesn't need it.

## What a mod may do with page text

**Decided on 14 December 2026: mods may read it. You decide which mods may send things out.** Reading needs no permission, and fetching does.

- **View and data mods have no network today**, so there is nothing to allow yet. When they get it, it is a permission that you give to each mod. The [hooks plan](12-hooks-plan.md) says how it could be built safely.
- **There is one other way out:** `openTab` and `navigateTab` can open any address, and an address can contain text. A bad mod could send a page's text that way, without any permission. The permission for the network should cover this too, such as by asking before a mod opens a website you never visited. Until then, only install mods that you trust.
- **Mods can pass text to each other** through data mods. So what counts is whether any mod that gets the text may fetch.
- **This is also true for the sites in `neverOn`.** That list stops site mods, and Cmd+F should work everywhere.

## Decisions

| Question | Suggestion |
|---|---|
| Does a mod get the text around each match, or only numbers? | **Decided: all of it**, see [above](#what-a-mod-may-do-with-page-text) |
| Where is the find box? | `topRight`, as in most browsers. In the middle it would cover the matches. Cmd+T stays in the middle |
| What is the setting called? | `position`. `place` is close to it, but `position` is the usual word, also in CSS |
| What is a panel without a frame called? | `frameless`. It is a setting of the same floating panel, not a second kind, so opening, closing and the keyboard work the same |
| Does the position decide what a click outside does? | No, `closeOnClickOutside` does, so you can read it in the file and combine it with any position |
| Does it keep your last search? | **Decided: no.** The box starts empty each time, like every floating panel, so it needs no data mod |
