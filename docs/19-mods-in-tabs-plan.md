# 19. View mods in a tab: plan

Written on 14 December 2026, and built on the same day: [step 1](#step-1-a-mod-in-a-tab-m). Everything is [decided](#decisions).

**The goal: an action opens a tab, and a view mod draws everything in it, with GPUI.** It is for screens such as bookmarks and downloads. The mod can do what every view mod can: read data mods, run actions, and use `core/ui` and the theme.

**It isn't a new type of mod.** Any view mod can be in a panel or a floating panel today. A tab becomes the third place, and nothing in the mod changes.

HTML is [left out](#not-now). These screens need data mods and actions, which HTML would need a second way to reach.

## What you write

An ordinary view mod, such as `mods/bookmarks-page/`. Nothing goes in the layout itself, because a tab needs no size or position. You open it by its address, `mod://bookmarks-page`: type it in the address bar or the box of Cmd+T, or give it to a key, a menu item or a button. `tab-opener` already has the action for that:

```json
{ "cmd-alt-b": { "action": "tab-opener.openTypedText", "arguments": { "text": "mod://bookmarks-page" } } }
```

```js
runAction("tab-opener.openTypedText", { text: "mod://bookmarks-page" });
```

**A mod decides whether a second tab opens, not Rust.** The browser allows any number of tabs with the same mod, each with its own state. `tab-opener` shows the one that is open, and you can change that in your own copy. It is one new rule in `openTypedText`:

```js
const open = url.startsWith("mod://") && getOpenTabs().find((tab) => tab.url === url);
if (open) showTab(open.id);
else if (tabId) navigateTab(tabId, url);
else openTab(url);
```

## The main idea: the tab has an address

**A tab that shows a mod has the address `mod://bookmarks-page`.** The rest of the browser already works with addresses, so most of it needs no change:

| Already works with any address | So for a mod's tab |
|---|---|
| Tabs are saved with their address | It comes back after a restart. The database doesn't change |
| `tab-organizer` keeps order, folders and pins by tab ID | You can pin it, move it and put it in a folder |
| `history` reopens a closed tab by its address | Cmd+Shift+T brings it back |
| `history` keeps only `http`, `https` and `file` visits | It isn't listed as a website you visited |
| `tab-opener` passes on typed text that has a scheme | You can type `mod://bookmarks-page` |

The [first design](03-tabs.md#the-tab-record) had a `type` on each tab, and `openModInTab()`. Then storage, history and every mod that opens tabs would need a second case.

## How it behaves

| When | What happens |
|---|---|
| You open its address, and no tab has it | From the address bar, it takes the tab on screen. From Cmd+T, a key or a menu item, a new tab opens |
| A tab has it already | `tab-opener` shows that tab, also if you typed the address in another one. `openTab("mod://…")` and Duplicate still make a second one, with its own state |
| You switch to another tab and back | The mod keeps running, with everything on `this`, such as typed text and the scroll position |
| You close the tab | The mod stops |
| The browser restarts | The tab is back. Its mod starts when the tab is first shown, and `this` is empty |
| You save the mod | It reloads in its tab, as in a panel |
| The mod is broken, frozen or gone | The tab stays and says why, as a panel does |
| Its title | The `title` in `mod.json` |
| You type a web address while it is on screen | The website loads in the same tab, and the mod stops. Back doesn't return to the mod |
| The mod takes a tab with a website | The website's back list is gone |
| `mod://` has no name, or one that isn't installed | The tab says so |
| Back, Forward, Reload, zoom, find in page | Do nothing, or find nothing |
| Keys, such as Cmd+W | Work. The tab's area has the keyboard, and the mod can give it to a text field |
| A key for one of the mod's own actions | Works while its tab is on screen |
| A website links to `mod://…` | Refused. [Websites can't open internal pages](02-browser-view.md#security-rules) |

## How it works

**The layout treats the mod as one more panel, with the tab's ID.** Reloading, freezes, errors and actions all go by panel, so they work for tabs too.

```mermaid
sequenceDiagram
    actor You
    participant Opener as tab-opener (mod)
    participant Browser
    participant Layout
    participant Reload as Live reload
    participant Runtime as Mod runtime

    You->>Opener: openTypedText({ text: "mod://bookmarks-page" })
    Opener->>Browser: openTab("mod://bookmarks-page"), or showTab(id)
    Note over Browser: A tab, but no web page
    Browser-->>Layout: The shown tab has changed
    Layout-->>Reload: This panel needs a view
    Reload->>Runtime: start_mod(panel, copies)
    Runtime-->>Reload: A view
    Reload->>Layout: replace_view(panel, view)
    Note over Layout: Draws it where the page would be
```

### What changes between the boxes

| Box | Change |
|---|---|
| Tab store | Says what a tab shows: a page, or a mod and its ID. This is the only code that understands `mod://` |
| Browser | Makes no web page for such a tab. Refuses `mod://` from a website, also in a new window. Is told the titles of mods. Says which tab is leaving, also if it has no page |
| Layout | `panels()` and `panels_on_screen()` include the mods in tabs. New event, `PanelsInTabsChanged`: a mod came into a tab and needs a view, or is gone from one. Drops the view when its tab closes or goes elsewhere |
| Live reload | Starts the mod when it hears that event, and forgets what was wrong with a mod that is gone |
| Core API | `openTab` and `navigateTab` accept `mod://`. A decision about a website's link still doesn't |
| `tab-opener`, a mod | `openTypedText` shows the open tab of a mod. No new action |

The web engine doesn't ask macOS for another app when a website links to `mod://`. The actions box, mod finder, mod runtime, storage, data mods and problem list keep their interfaces.

### Easy to get wrong

- **Saving `layout.json` must not close these mods.** `set_layout` drops every view that isn't in the file.
- **A website can open a window at `mod://…`.** WebKit makes a page that never loads, but the address would be saved, and become a real mod tab after a restart. So the browser refuses it when the window opens.
- **Closing the tab may flash "No tab open"** while a mod chooses the next one. A page stays on screen until then, and the mod's view must too.
- **The keyboard must leave the page** when you switch from a website to a mod's tab, or you type in a page that you can't see.

## Steps

### Step 1: a mod in a tab (M)

Everything above, with a small mod in `test-config/`: a counter, a text field and a button that opens a website. Also the [map](architecture.html) and the [guide for mods](../.claude/skills/change-mod-writing/SKILL.md).

| Checklist step | You see |
|---|---|
| `open_a_mod_in_a_tab` | The menu item opens it in a tab with its title. Choosing it again shows the same tab |
| `a_mod_in_a_tab_keeps_its_state` | Count to 3, visit another tab and come back: still 3. The same after you save `layout.json` |
| `type_in_a_mod_in_a_tab` | Typing goes to the mod, and Cmd+W closes the tab |
| `a_mod_in_a_tab_comes_back` | It is there after a restart, and after closing it and pressing Cmd+Shift+T |
| `a_broken_mod_in_a_tab_says_why` | The error is in the tab. Fix the file, and it works |
| `websites_can_not_open_a_mod` | A link to `mod://…` on a test page does nothing |

Each has a test of the same name. Only the last one needs real WebKit, in a browser that a test has open already. The rest use the fake web engine.

### Later, not in this plan

There is no bookmarks screen yet. `bookmarks-page` is only the example in this document.

| Screen | What exists | What is missing |
|---|---|---|
| **Bookmarks** | The data mod and a small panel, only in `examples/bookmarks-test/` | Your requirements, shipping them, and the screen. No Rust |
| **Downloads** | Another agent is building [downloads](20-downloads-plan.md): the Downloads box, `core/downloads`, and the view mod `downloads-list` in a floating panel | Perhaps nothing: `downloads-list` can open in a tab as it is. A larger screen would be a view mod of its own, with the same data |

**Start step 1 when downloads is committed.** Both change `src/connect_boxes.rs`, `src/core_api_for_mods.rs`, `test-config/` and the map.

## Not now

- **HTML and JavaScript in the tab.** The address leaves room for it: such a mod could have a `mod://` address too.
- Going back from a website to the mod that was in the same tab.
- Addresses inside a mod, such as `mod://bookmarks-page/work`, and `props`.
- A title that the mod changes itself, such as "Downloads (2)".

## Decisions

| Question | Decided on 14 December 2026 |
|---|---|
| GPUI or HTML? | **GPUI** |
| Which mods can open in a tab? | **Every view mod**, without a setting |
| What if it is open already? | **A mod decides, not Rust.** `tab-opener` shows the open tab |
| You click a bookmark in the tab. Where does it open? | **In a new tab**, so the list stays. In the same tab, people would expect Back to return to the list, which is extra work in the browser box |
| What icon does the tab have? | **The first letter on a gray background**, such as B, as for a website without an icon |
| What comes after step 1? | **Nothing in this plan.** Bookmarks come later |
