# 12. Hooks: moving behaviour from Rust into mods

Written on 13 December 2026, from reading `src/`, `mods/` and the source of gpui-shell 0.13.0 and gpui-pre 0.3.16. The table says what is built. Where the result differs from the plan, [What we built](#what-we-built-and-what-differs) is right, and the plan is kept as it was written.

## Progress

| Step | Status |
|---|---|
| 1. [Mods hear about tabs](#step-1-mods-hear-about-tabs-m) | **Built** on 13 December 2026. [What differs](#step-1) |
| 2. [New tabs and the start page](#step-2-new-tabs-and-the-start-page-m) | **Built** on 13 December 2026. [What differs](#step-2) |
| 3. [A way out when your mods are broken](#step-3-a-way-out-when-your-mods-are-broken-s) | **Built** on 13 December 2026. [What differs](#step-3) |
| 4. [Rename places to panels](#step-4-rename-places-to-panels-s) | **Built** on 13 December 2026. [What differs](#step-4) |
| 5. [Address bar and menus](#step-5-address-bar-and-menus-m) | **Built** on 13 December 2026. [What differs](#step-5) |
| 6. [Decisions, links and visits](#step-6-decisions-links-and-visits-m) | **Built** on 13 December 2026, without the move to another thread. [What differs](#step-6) |
| 7. [The rest of what mods can ask for](#step-7-the-rest-of-what-mods-can-ask-for-several-m) | **Built** on 13 December 2026, without [downloads](#later-downloads) and [`browser.onIdle`](#later-the-idle-event), which are put off. [What differs](#step-7) |
| 8. [The test: new features, no Rust](#step-8-the-test-new-features-no-rust-s) | **Nine of ten work.** The tenth needs downloads. Not yet tried by an agent that sees no Rust. [What differs](#step-8) |
| Later: [shortcuts](#later-shortcuts), and [events from mods](#later-events-from-mods) | Not planned in detail |

Where this disagrees with [Storage and data mods](04-storage-and-data-mods.md#commands-events-and-decisions), this one is newer. Places in the window are called **panels** here: see [step 4](#step-4-rename-places-to-panels-s).

## The goal

**Someone who can only change mods can build what they want, and never needs new Rust.** Changing websites themselves is for [user scripts](13-site-mods-plan.md), a separate system.

> **The core records what happens and carries out requests. Mods decide what to do about it.**

**Rust has sensible defaults, and mods can change every one of them.** A default is what happens when no mod says otherwise. It is never a limit. The only exceptions are what keeps you safe: quitting, security, saving your data, and showing and stopping broken mods.

The plan doesn't reach that everywhere yet. Mods can't change the window's title and size, quitting with the last window, or the shared logins. Those wait for several windows and profiles.

Hooks alone don't reach that goal. A mod needs two things from Rust:

| | Example | If it is missing |
|---|---|---|
| **A hook:** Rust tells or asks the mod | "A tab closed", or "Which tab is next?" | The mod never gets its turn |
| **A request:** the mod tells Rust to do something | "Open a tab in the background" | The mod knows what to do, but can't |

Today mods have few of either. Steps 1, 2 and 6 add most hooks, and [step 7](#step-7-the-rest-of-what-mods-can-ask-for-several-m) the requests. Step 7 is the larger part of the goal.

No design can promise that nobody *ever* needs new Rust. If WebKit can do something and no request exposes it, a mod can't reach it. So requests should be general (fetch data from a website), not one for each feature (list my GitHub pull requests).

**No patch is needed** for any of this. [One small patch may be worth it](#would-a-patch-be-simpler), for a detail.

## What is in place now

```mermaid
flowchart TB
    subgraph rust["Rust: you can't change this"]
        policy["Behaviour: next tab, shortcuts, menu, start page, typed addresses"]
        facts["Facts and requests: tabs, pages, storage"]
        router["Data mods box: passes on reads and actions"]
    end
    subgraph mods["Mods: you can change these"]
        view["View mods, such as vertical-tabs"]
        data["Data mods, such as tab-organizer"]
    end
    view -->|"read tabs, ask for changes"| facts
    data -->|"read tabs, ask for changes, save"| facts
    view -->|"read results, run actions"| router
    data -->|"wait for the next request"| router
```

| Works today | Where |
|---|---|
| A view mod draws a part of the window, and reloads when you save it | [`src/mod_runtime.rs`](../src/mod_runtime.rs), [`src/live_reload.rs`](../src/live_reload.rs) |
| A data mod saves items, and offers `queries` and `actions` | [`src/data_mods.rs`](../src/data_mods.rs) |
| Your copy of a mod replaces the shipped one. If your copy doesn't load when the browser starts, the shipped one runs | [`src/mod_runtime.rs`](../src/mod_runtime.rs) (312-349) |
| Mods can open, show, close and navigate tabs, go back and forward, and reload | [`src/core_api_for_mods.rs`](../src/core_api_for_mods.rs) (61-83) |
| A changed tab reruns the queries that read tabs, and redraws views | [`src/connect_boxes.rs`](../src/connect_boxes.rs) (133-143) |

**What is missing:** a mod runs only when someone looks at it, clicks in it or calls it. It can't act on its own when a tab opens or closes, can't own a shortcut that works while a page has the keyboard, and can't change what Rust decides. It also can't wait, read the network, or touch a page's contents.

**What makes hooks cheap:** Rust never calls JavaScript. A data mod *waits for its next request*, and Rust hands it one. A hook is one more kind of request in that same queue. Time limits, errors, reloading and freezes are already handled there.

## Audit: what Rust decides today

File names are in `src/`. "Default" means that Rust keeps a simple version, used when no mod decides otherwise.

### Tabs

| Behaviour | Where | Verdict |
|---|---|---|
| Closing the shown tab shows the most recently viewed one | `browser.rs:141-152`, `tabs.rs:143-148` | **Keep as the default.** A mod can decide otherwise |
| A new tab is always shown at once | `browser.rs:135-139`, `216-229` | **Keep as the default.** A mod can pass `{ show: false }` to open one in the background |
| A window opened by a page becomes a tab, and is shown | `browser.rs:269-276`, `web.rs:211-240` | **Keep as the default.** On `tab.onOpen`, a mod can go back to the other tab or close the new one. The new tab may be seen briefly first. If that bothers anyone, make it a decision |
| A page that closes itself closes its tab | `browser.rs:277` | **Keep.** WebKit has finished with that page. The next tab is still a mod's choice |
| New tabs go at the end | `tabs.rs:86-97` | **Keep as a fact:** it is the order of opening. `tab-organizer` already owns the order you see |
| Next and previous follow the order of opening, and wrap round | `layout.rs:199-210` | **Move.** It is wrong today, because it ignores `tab-organizer` |
| Only the shown tab loads when the browser starts, and others when first shown | `browser.rs:120-132`, `154-167` | **Keep as the default.** It is about memory. A `loadTab` request, in step 2, lets a mod load more |
| If the saved shown tab is gone, the most recently viewed one is shown | `browser.rs:130` | **Keep.** Mods aren't running yet. It is the same default as above |
| Showing a tab gives the keyboard to its page | `browser.rs:166` | **Keep as the default.** In step 2, a mod can pass `{ focusPage: false }` to `showTab` |
| A page that can't be opened is only reported in the terminal | `browser.rs:162` | **Move** what to do about it: the `page.onLoadFail` event |
| An empty address becomes `about:blank` | `browser.rs:239-240` | **Keep.** WebKit needs an address |
| A saved title stays until the page has one | `browser.rs:281-300` | **Keep.** It is which fact is true, not a choice |

### Shortcuts, menus and the address field

| Behaviour | Where | Verdict |
|---|---|---|
| Cmd+T, Cmd+W, Ctrl+Tab, Ctrl+Shift+Tab, Cmd+[, Cmd+], Cmd+R | `layout.rs:45-67`, `627-649` | **Move** all seven, but [later](#later-shortcuts). Until then they stay in Rust |
| Pages can't take those keys | `layout.rs:71-81` | **Keep** the mechanism. Later, `shortcuts.json` says which keys |
| Back, forward, reload and close act on the shown tab | `layout.rs:212-225` | **Move**, with the shortcuts |
| Right-click on any mod opens a Rust menu with an address field and help text | `layout.rs:34-43`, `227-251`, `278-316`, `411` | **Delete.** It was made for testing. It also stops a mod from having its own right-click menu |
| A typed address gets `https://` | `layout.rs:253-276` | **Move.** A mod can then also search |
| The start page is duckduckgo.com | `layout.rs:35`, `192-196` | **Move**, but Cmd+T keeps its own copy until the shortcuts move |
| It opens when there are no tabs | `layout.rs:146-148` | **Move.** It must wait until mods run |
| Cmd+Q, and Quit in the menu bar | `main.rs:120-139` | **Keep.** You must always be able to quit |
| Cut, copy, paste and select all | `main.rs:122-137` | **Keep.** macOS connects these to pages and text fields itself |
| What else is in the menu bar | `main.rs:127-139` | **Move** later: mods add items, Rust adds its own |

### The window

| Behaviour | Where | Verdict |
|---|---|---|
| Which mods are shown, and where | `layout/layout_file.rs:34-62` | **Already yours**, in `layout.json`. Mods can't change it while running: step 7 |
| Dragging lines, and smallest sizes | `layout.rs:28-32`, `318-398` | **Keep.** Rust must measure and draw panels. Smallest sizes could go in `layout.json` |
| Dragged sizes are forgotten | `layout.rs:172-190` | **Move** the choice: a request to set a panel's size, and later `panel.onResize` |
| Colours of lines, panels and text | `layout.rs:410`, `497-501`, `616-626` | **Move** to a settings file, later. Not a hook |
| "No tab open" | `layout.rs:552-564` | **Move** later, to a mod drawn in that panel. An empty page area is enough without one |
| Problems shown above a mod | `layout.rs:412`, `566-590` | **Keep.** A broken mod can't report itself |
| Window title and size, and quitting with the last window | `main.rs:76-88` | **Keep** until there are several windows |
| Lost focus goes to the page | `layout.rs:132-135` | **Keep.** Otherwise shortcuts stop working |

### Safety, saving and reloading

| Behaviour | Where | Verdict |
|---|---|---|
| Pages open windows only after a click or key press | `web.rs:55-58` | **Keep.** Security |
| Only certain kinds of address load | `core_api_for_mods.rs:33-35`, `316-328` | **Keep.** Security |
| All pages share one set of logins | `web.rs:40`, `54` | **Keep** until profiles exist |
| A mod that freezes is stopped, and restarted once | `live_reload.rs:28-32`, `144-226` | **Keep.** But after the second freeze, run the *shipped* copy: step 3 |
| When tabs are saved, and daily backups | `tab_saver.rs:18`, `storage.rs:26-31` | **Keep.** Losing data isn't a preference |
| Time limits, and the number of problems kept | `data_mods.rs:70`, `problem_list.rs:9-11` | **Keep.** They protect you from mods |

**What mainly stays in Rust:** quitting, the menu item from step 3, simple [defaults](#all-decisions), problems, security, saving, and drawing panels. The shortcuts are the last to leave.

## The hooks

A data mod can export two more groups, beside `queries` and `actions`:

```js
import { saveItem } from "core/data";

/** @satisfies {import("core/data").DataMod} */
export default {
  events: {
    // "This happened." Do what you like. Nothing is returned.
    async "tab.onClose"({ tab }) {
      await saveItem({ url: tab.url, title: tab.title });
    },
  },
  decisions: {
    // "What should happen?" Return one of the allowed answers, or nothing.
    "link.onPressDecision"({ url }) {
      if (url.startsWith("https://github.com/")) return { where: "newTab", url };
    },
  },
};
```

| | Action (exists) | Event | Decision |
|---|---|---|---|
| Says | "Do this" | "This happened" | "What should happen?" |
| Who gets it | One mod | Every mod that lists it | Every mod that lists it |
| Returns | A result, if it likes | Nothing | One of the allowed answers, or nothing for "no opinion" |
| Rust waits for it | No | No | Yes, for up to 150 ms |
| May save and change tabs | Yes | Yes | No. It only reads, like a query |
| If no mod does anything | | Nothing happens | **Rust's default is used** |
| If it fails | The caller gets the error | It is listed as a problem, and others carry on | It is listed as a problem, and counts as no opinion |

**Which one to use:**

- A button or a shortcut runs an **action**. That action decides for itself what "new tab" means.
- To react to what happens, use an **event**.
- A **decision** is only for when Rust must stop and ask before it can go on. For example, WebKit asks whether to load a link here. If a mod only heard that a link was clicked, the page would already be loading.

**Every decision has an event beside it.** The decision comes first, and then the event tells every mod what happened:

| Decision: "what should happen?" | Event: "this happened" |
|---|---|
| `link.onPressDecision` | `link.onPress`, with where it opened |
| `tab.onCloseDecision` | `tab.onClose` |

So a mod that only wants to know uses the event, and never holds anything up. That is why a decision only reads: to save something, use the event. A decision may still return nothing, when its rule doesn't apply.

### Names

**Every name starts with an entity**, such as `tab` in `tab.onClose`.

| Form | Kind | Means |
|---|---|---|
| `onX` | Event | It happened |
| `onXDecision` | Decision | It happened, and Rust asks what to do about it |

| Entity | What it is |
|---|---|
| `browser` | The app itself |
| `tab` | One tab, whether or not its page is loaded |
| `page` | The website inside a tab |
| `link` | A link in a page that you clicked |
| `download` | One file that is being downloaded |
| `panel` | One area of the window that shows a mod, such as the tab list on the left |

### All events

| Event | When | Arguments | Step |
|---|---|---|---|
| `browser.onStart` | Your tabs are restored, and data mods run | none | 2 |
| `browser.onIdle` | You haven't used the browser for 5 minutes. Good for slow work | none | 7 |
| `tab.onOpen` | A tab opened | `{ tab, openedBy }`. `openedBy` is a mod's name, `"page"` or `"browser"` | 1 |
| `tab.onShow` | Another tab came on screen | `{ tabId, previousTabId }` | 1 |
| `tab.onClose` | A tab closed | `{ tab, closedBy, wasShown }`. `closedBy` is like `openedBy` | 1 |
| `link.onPress` | You clicked a link, and it is decided where it opens | `{ tabId, url, modifiers, mouseButton, where }`. `url` and `where` are what was decided. With `"nowhere"`, `url` is the link's own | 6 |
| `page.onNavigate` | A tab reached a new address. History saves this | `{ tabId, url }` | 6 |
| `page.onLoad` | The page has finished loading | `{ tabId, url }` | 6 |
| `page.onLoadFail` | The page couldn't load | `{ tabId, url, problem }` | 6 |
| `download.onFinish` | The file is complete | `{ download }` | 7 |
| `download.onFail` | The download failed or was stopped | `{ download, problem }` | 7 |

`tab` is a copy from that moment, so it still has the title of a tab that has closed. It gets one new field, `openerId`: the tab it was opened from, if any. It is forgotten when the browser quits.

**Tabs that come back when the browser starts send no `tab.onOpen`,** and neither does anything else that happens before data mods run. A mod that needs those tabs reads `getOpenTabs()`.

Titles, loading progress and download progress are **not** events. They change many times a second. A query that reads them runs again when they change.

**Later, when a mod needs them:**

| Event | When |
|---|---|
| `browser.beforeQuit` | The browser is about to quit. Mods get a moment to save, and can't stop it |
| `panel.onResize` | You finished dragging a panel's edge |

### All decisions

There are only two. Events cover nearly everything else.

| Decision | Rust asks | Rust's default | What a mod could do with it |
|---|---|---|---|
| `link.onPressDecision` | You clicked a link. Where does it open? | Here | Cmd+click opens a background tab. GitHub links get a new tab. No YouTube during focus time. YouTube links go to another site that shows the same video |
| `tab.onCloseDecision` | The tab on screen is closing. Which one is shown next? Not asked if it was the last tab | The most recently viewed one | Go back to the tab that opened it. Stay in the same folder. Never land on a pinned tab |

Both come in step 6. Until then, the most recently viewed tab is next, as today.

What you can return, and what you can't:

| Decision | Allowed | Not allowed |
|---|---|---|
| `link.onPressDecision` | `{ where, url }`, with `"here"`, `"newTab"` or `"backgroundTab"`, and the full address to open: the link's own or another. Or `{ where: "nowhere" }` | Leaving out `where` or `url`. An address of a kind that mods can't open |
| `tab.onCloseDecision` | The ID of any other open tab | The tab that is closing, or a new tab. You can't stop it closing |

**Types say the same,** in `core/data`, so an editor suggests the answers and `change-browse check` refuses others:

```ts
/** Returning nothing means "no opinion". */
type Answer<Allowed> = Allowed | undefined | Promise<Allowed | undefined>;

interface Decisions {
  /** You clicked a link. Default: it opens here. Return the same `url`, or another address to open instead. */
  "link.onPressDecision"?(question: {
    tabId: string;
    url: string;
    modifiers: ("cmd" | "shift" | "alt" | "ctrl")[];
    mouseButton: "left" | "middle";
  }): Answer<
    | { where: "here" | "newTab" | "backgroundTab"; url: string }
    | { where: "nowhere" }
  >;

  /** The tab on screen is closing. Return the ID of the tab to show next. Default: the most recently viewed. */
  "tab.onCloseDecision"?(question: { closingTab: Tab }): Answer<string>;
}
```

A mod can change both at once:

```js
"link.onPressDecision"({ url, modifiers }) {
  return {
    where: modifiers.includes("cmd") ? "backgroundTab" : "here",
    url: url.replace("https://www.reddit.com/", "https://old.reddit.com/"),
  };
}
```

- **One mod decides both.** Rust uses the whole answer of the first mod with an opinion, and never mixes the `where` of one with the `url` of another.
- **A changed address isn't asked about again,** so two rules can't send a link round in circles.
- **Only clicks on links.** A typed address, a redirect by the website and what a page loads by itself don't come here.

**Considered and dropped,** until someone needs them:

| Dropped | Instead |
|---|---|
| Where a window that a page wants opens | It is a new tab, shown at once. A mod can react to `tab.onOpen` |
| Which folder a download goes to | One setting. A mod with access to `files` can move it after `download.onFinish` |

Events get types in the same way, and return `void`. Types can't see everything, such as whether a tab is still open. So **Rust checks every answer again**. A wrong one is listed as a problem that names the allowed answers, and counts as no opinion.

**No flash:** the closing tab leaves the list of tabs at once, but its page stays on screen, without reacting to clicks, until Rust knows the next tab. Then they are swapped in one go. If no mod lists `tab.onCloseDecision`, that is immediate.

### Rules

| | Rule |
|---|---|
| **Order of events** | None is promised. Every mod gets an event, and none should depend on being first |
| **Order of decisions** | All mods are asked at the same time. The first in this order with an opinion wins: your mods by name, the shipped mods by name, Rust's default |
| **Time for a decision** | 150 ms in total to answer. Then the best answer that did arrive is used, or the default. A late one is ignored |
| **Time for an event** | 10 s, as for an action |
| **If things changed meanwhile** | If you show another tab while a decision is open, yours stays. But a request from a slow *event* still runs, so it should check `getShownTab()` first |
| **One at a time** | A mod handles one action or event at a time, in order. A decision may **pass** one that is running, so a mod that is busy saving doesn't hold up a link. That is why it only reads |
| **Loops** | Rust knows which event or action each request came from. After 16 steps in one chain, it stops, and lists the mods in it |
| **Reloading** | Waiting events go to the new version. One that was being handled isn't repeated, because half of it may be saved |
| **A stopped mod** | Its events wait, up to 1,000. Then the oldest are dropped, and a problem says so. It is skipped for decisions |
| **Misspelled names** | An error with the valid names, and `change-browse check` finds it too. |
| **Starting** | Tabs are restored, then data mods load, then `browser.onStart`, then views |

## Would a patch be simpler?

**No, not for hooks.** The limits we looked at:

| Limit | Effect | Without a patch | With a patch | Suggestion |
|---|---|---|---|---|
| Rust can't call a JavaScript function | A hook can't be `on("tab.onOpen", fn)` | Mods export functions and wait for requests. Built, about 75 lines | Saves those lines. Mods look the same | **No patch** |
| A stuck mod **freezes the window for 5 s**. While it loops, our 150 ms timer can't run either | Hooks run on every close and link click, so a bad one is noticed more | Run data mods on their own thread, with our own QuickJS. Then we choose the limits, and the window never freezes. Mods don't change. M or more | Make the fixed limits adjustable: a few lines. It still freezes, but shorter | **No patch.** Do the thread after step 6 |
| A mod can't focus a text field | Cmd+L can't put the cursor in the address bar. This only matters once mods have [shortcuts](#later-shortcuts) | Focus an element around it, then move to the next field. Or register a text field of our own with gpui-shell | Add `focus()` to the text field: a few lines. The one-time-code field already has it | Try the first. **If it fails, this is the patch to make** |
| Mods' dialogs need gpui-shell's own window root | `window.open_dialog` doesn't work here | `Popover` doesn't need it | Large | **No patch** |
| Shortcuts can only be added, or all cleared | Clearing removes text-field keys too | Keep a copy of the other bindings, and put them back | Add a way to remove some | **No patch** |

A patch means keeping our own copy of gpui-shell and merging each new version. If we make one, also offer it to the gpui-shell project, so that we can drop ours.

### Not tested

- How long a decision takes. A query there and back took 1 to 2 ms, so expect the same. Step 1 measures it for events.
- Keeping a closed page on screen until the next one is ready.
- For shortcuts, later: clearing and putting back key bindings while the browser runs.
- `Popover` above a live web page.
- For shortcuts, later: the two ways to focus a text field.
- For shortcuts, later: `waitForCommand` in a view, across a reload.

## Who owns what

Four shipped data mods use hooks:

| Mod | The question it answers | Hooks |
|---|---|---|
| `tab-organizer` | Where do tabs go, and which one shows? | `tab.onOpen`, `tab.onClose`, `tab.onCloseDecision`, `link.onPressDecision` |
| **New:** `tab-opener` | What opens in a new tab? | `browser.onStart` |
| **New:** `history` | Where have I been? Also reopens closed tabs | `tab.onClose`, and `page.onNavigate` from step 6 |
| **New:** `downloads` | What did I download? | `download.onFinish`, `download.onFail` |

`address-bar`, `vertical-tabs`, `bookmarks`, find in page and the command palette need no hooks. They draw, or answer your clicks.

The first two are separate because `tab-opener` needs to know nothing about order, folders or pins. It asks for a tab, and `tab-organizer` hears `tab.onOpen` and gives it a place. The start page and search are also what people will probably change most, and a copy of `tab-opener` is small.

| Behaviour | Mod | To change it |
|---|---|---|
| Next and previous, place of a new tab | `tab-organizer` | Copy it to your `mods` folder, and edit |
| Which tab is next after a close | `tab-organizer`, because it knows the order, folders and pins. Uses `tab.onCloseDecision` | A small mod with that decision, which comes first. Or copy `tab-organizer`, and edit |
| Where a link opens, also with Cmd+click and middle click | `tab-organizer`, because good rules need folders and pins. Uses `link.onPressDecision` | A small mod with that decision, which comes first. Or copy `tab-organizer`, and edit |
| New tab, start page, typed address or search | **New:** `tab-opener`, a data mod. Only actions and events | Copy it to your `mods` folder, and edit. The start page is one line |
| Close, back, forward and reload | None. They only ask Rust, and there is nothing to decide | Change the button that does it |
| Address field | **New:** `address-bar`, a view mod | Move or remove it in `layout.json`, or copy it and edit |
| Right-click menu of a tab | `vertical-tabs` | Copy it and edit |
| Which keys do what ([later](#later-shortcuts)) | None. One central file | `shortcuts.json` |

**Why links go in `tab-organizer`:** a data mod can't read another one. In a mod of their own, links couldn't follow a rule such as "links in pinned tabs open in a new tab".

Rust never names any of these mods. If `tab-organizer` is gone, nothing breaks.

## Black boxes

| Box | Change |
|---|---|
| Data mods | Two more kinds of request. Order, time limits and loop guard. Other boxes can tell mods something, or ask them and get an answer or nothing |
| Core API for mods | The new `events` and `decisions` groups with their types, checks of every answer, `wait`, and options for `openTab`. Later, step 7's requests |
| Browser | Says what happened, asks what should happen, and **owns every default**. It doesn't know that mods answer |
| Tab store | Remembers which tab opened which. Not saved |
| Web engine | Step 1: says which tab a page's new window came from. Step 6: reports navigation, loading and link clicks |
| Window layout | **Loses** the menu, start page and typed addresses, and later the shortcuts. Calls places panels |
| Live reload | Falls back to the shipped copy after two freezes |

## Order of work

S is a day or two, and M is several days to two weeks. Each step also updates [the map](architecture.html), and the mod-writing skill in `.claude/skills/change-mod-writing/`, because agents only know the hooks that are written there.

### Step 1: mods hear about tabs (M)

Events are the most useful part, and they need no default. They still test time limits, failures, loops and reloading.

- Add `events` and its types, with `tab.onOpen`, `tab.onShow` and `tab.onClose`, and the loop guard.
- `openerId` for tabs that a page opened.
- `history` starts here. It keeps the newest 100 closed tabs, and `reopenLastClosedTab` opens the last one again. `vertical-tabs` gets a button for it, which is there only if `history` works.
- Not yet: decisions.

**Done when:**

- Reopening works, also after a restart, and needed no Rust of its own.
- Two mods hear the same event, and one that fails doesn't stop the other.
- Events that arrive while a mod reloads reach the new version.
- The browser starts with ten saved tabs, and no mod gets `tab.onOpen` for them.
- A mod that opens a tab for every opened tab is stopped, with a clear problem.
- `change-browse check` refuses a misspelled event, with file and line.
- The time from an event to the mod is measured, also with 100 tabs closed at once.

### Step 2: new tabs and the start page (M)

- Add `browser.onStart`.
- `openTab(url)` still shows the new tab. A mod can pass `{ show: false }` to open it in the background, and `openerId` to say which tab it came from.
- `loadTab(id)` loads a page without showing it, and `showTab(id, { focusPage: false })` leaves the keyboard where it is.
- `openTab` returns the new tab's ID, so a mod can do something with it. Today it returns nothing.
- `wait(milliseconds)` for data mods.
- `tab-opener` opens the start page. `START_URL` stays in Rust for Cmd+T, until [shortcuts](#later-shortcuts) move.

**Done when** changing the start page needs no Rust, and a tab opened from another goes below it.

### Step 3: a way out when your mods are broken (S)

This must come **before** Rust loses its menu and, later, its shortcuts. The shipped mods are the fallback, so Rust doesn't need its own list of tabs.

- If your copy of a mod freezes twice, the shipped copy runs, and the window says so.
- A fixed menu bar item, **Restart Without Your Mods**. It ignores your mods and layout, and deletes nothing.
- Change ARC-2 in [Architecture](01-architecture.md). It now says: "with every mod disabled, you can open, see, switch and close tabs". It should say: "with every mod *of yours* disabled".

**Done when** every data mod in your folder has an endless loop, and you can still reach your tabs with the mouse and keyboard.

### Step 4: rename places to panels (S)

"Place" is a vague word for one area of the window that shows a mod. The code, the docs and the messages that you see all use it today. Rename it before mods can use it, because changing it afterwards breaks them. Nothing else changes.

**Done when** no code, message or doc says "place" for an area of the window, and your `layout.json` works as before.

### Step 5: address bar and menus (M)

- `address-bar`, which you click to type in. It also has buttons for back, forward, reload and a new tab.
- `vertical-tabs` gets a close button and its own right-click menu.
- The Rust menu and its address field go.

**Done when** the browser can be used for a day without the Rust menu, "cats" searches and "example.com" opens, and changing the search engine needs no Rust.

### Step 6: decisions, links and visits (M)

- Add `decisions` and its types, with `link.onPressDecision` and `tab.onCloseDecision`.
- `tab-organizer` answers `tab.onCloseDecision`. It starts with today's behaviour, the most recently viewed tab, so nothing changes until someone edits it. Rust keeps the same rule as its default, for when `tab-organizer` is missing or fails.
- `tab-organizer` answers `link.onPressDecision`: Cmd+click and middle click open a background tab, and Cmd+Shift+click a new tab that is shown.
- **Decided:** Rust has no rule of its own for Cmd+click. It only passes on the `modifiers`. So if no mod answers in time, the link opens here.
- First try it on real pages, also with links that open a new window by themselves.
- `history` also saves every page you visit.
- Add the events `link.onPress`, `page.onNavigate`, `page.onLoad` and `page.onLoadFail`. The web engine box needs WebKit's navigation delegate, which we don't have yet.
- Only clicks on links ask a mod, not every request a page makes.
- A closed page stays on screen until the next one is ready.

**Done when:**

- Cmd+click opens a background tab, because `tab-organizer` says so, and without it the link opens here.
- Closing a tab shows the most recently viewed one, with and without `tab-organizer`. An example mod shows the tab that opened the closed one instead, and you never see an empty page area or the wrong tab.
- With two mods that disagree, yours wins over a shipped one.
- A mod that fails, gives a wrong answer or waits for a second leads to the default within 0.2 s, and to a clear problem for each.
- A mod can open another address instead of the link's own, here or in a new tab, and an address that isn't allowed is listed as a problem.
- A frozen mod delays a link, but never loses it.
- `change-browse check` refuses a wrong answer, with file and line.
- `history` misses no address while it reloads.

Then move data mods [to their own thread](11-data-mods-plan.md#later-off-the-ui-thread), so that a stuck hook no longer freezes the window.

### Step 7: the rest of what mods can ask for (several M)

Each row is a piece of its own, in this order:

| Entity | What it is | Requests | Makes possible |
|---|---|---|---|
| `page` | The website inside a tab | Find, zoom | Page search |
| `network` | Websites and services, without a page | Fetch data | GitHub lists, sync, AI tools |
| `files` | Folders that you allow | Read and write | Export, notes as files |
| `clipboard` | What you copied | Read and write | Copy a tab's address, clipboard history |
| `notifications` | Messages from macOS | Show one | Reminders |
| `panel` | One area of the window | Show, hide, resize, draw above the page | Command palette, hidden sidebar |
| `download` | One file | Start, pause, cancel | Download manager |
| `menuBar` | The menu at the top of the screen | Add items that run an action | Any action in the menu |

The events `browser.onIdle` and those for `download`, with the `downloads` mod, belong here too. `wait`, from step 2, covers timers.

> **Decided: code that runs in pages isn't part of hooks.** User scripts are [a system of their own](13-site-mods-plan.md), with their own permissions. They cover dark mode, reader view, site fixes and ad blocking.

gpui-shell can already allow network, folders and the clipboard for each mod separately. Today we allow none. A mod would ask in `mod.json`, such as `"needs": ["network:api.github.com"]`, and you approve it once.

**Never given to mods:** cookies and passwords, answers to camera or location questions, certificate errors, and the true address of a page.

**Done when** each row has one example mod that uses only documented functions.

### Step 8: the test: new features, no Rust (S)

Give an agent only a config folder and the mod-writing skill, with no Rust source, and ask for these:

| Ask for | Needs |
|---|---|
| A button that reopens the last closed tab | Step 1 |
| Close tabs not viewed for a week | Step 2 |
| Keep at most 20 tabs open | Step 2 |
| Open links to other sites in the background | Step 6 |
| History with search | Steps 5 and 6 |
| Show how long each page took to load | Step 6 |
| A command palette | Step 7 |
| Export my history to a file | Step 7 |
| Show my downloads beside the page | Step 7 |
| My GitHub pull requests beside the page | Step 7 |

**Done when** all ten work with no change in `src/`. Every one that fails shows a missing hook or request. Repeat this before each release, with new ideas.

## Later: shortcuts

**Not now.** The seven shortcuts stay in Rust until then, and Ctrl+Tab keeps following the order in which tabs were opened.

**Decided: one central file, `shortcuts.json`, beside `layout.json`.** Mods never mention keys. They only offer actions:

```json
{
  "cmd-t": "tab-opener.openNewTab",
  "ctrl-tab": "tab-organizer.showNextTab",
  "cmd-w": null
}
```

- The browser ships a default file. Yours lists only what you change, and `null` turns a key off.
- One key can't belong to two mods, and one file shows every shortcut.
- **Not an event** such as `shortcut.onPress`. Pages get keys first, so Rust must know beforehand which keys to keep from them. With an event, two mods could also react to the same key.
- **A new mod has no shortcuts** until you, or the agent that wrote it, add a line. So a mod never takes a key without you knowing.

What building it needs:

- A new box, Shortcuts, which owns all key bindings. In: the file. Out: "run this action".
- One kind of GPUI action for every shortcut, so one reservation per page covers any key.
- For Cmd+L: a way for a view mod to receive an action, such as `await waitForCommand("focusAddressField")`, and a way to focus a text field, which [may need a patch](#would-a-patch-be-simpler).
- The tests that press these keys today must load the shipped mods instead.

**Done when** `src/layout.rs` has no shortcuts, Ctrl+Tab follows the order on screen, and a new line in `shortcuts.json` works on save while a page has the keyboard.

## Later: events from mods

**Not planned.** Mods could also send each other events. For example, `bookmarks` sends `bookmarks.onAdd`, and a mod that syncs hears it. Nothing in this plan needs that, and it can be added later without changing any mod. A view already sees new bookmarks by reading them.

Add it when a mod has to react to what another mod did. It would reverse a rule in [Storage and data mods](04-storage-and-data-mods.md#commands-events-and-decisions).

## Later: downloads

**Put off on 13 December 2026, because it is a large piece of work.** No code for it exists. Until then, the `download` row of step 7, its two events, the `downloads` mod, and "Show my downloads beside the page" in step 8 wait too.

**What happens today:** the browser never tells WebKit to download anything. A link with the `download` attribute loads as a page (tried on real WebKit). From the code, a file that WebKit can't show shouldn't be saved either, but that wasn't tried.

### What WebKit offers

From the types in `objc2-web-kit` 0.3, which we already use. **None of this has been tried.**

| Need | WebKit |
|---|---|
| A link says that it is a download | `WKNavigationAction.shouldPerformDownload`. Answer `WKNavigationActionPolicy::Download` in the delegate that [`src/web.rs`](../src/web.rs) already has. It answers `Allow` now |
| The website sends a file instead of a page | A new delegate method, `decidePolicyForNavigationResponse`. Answer `Download` if `canShowMIMEType` is false, or if the header `Content-Disposition` begins with `attachment` |
| Getting hold of it | `navigationAction:didBecomeDownload:` and `navigationResponse:didBecomeDownload:` hand over a `WKDownload`. Give it a delegate at once |
| A mod starts one | `WKWebView.startDownloadUsingRequest`. It needs a web view, so keep a hidden one with the same cookies |
| Where to save it | The delegate answers `decideDestinationUsingResponse` with a path |
| Pause and resume | `WKDownload.cancel` gives resume data, or nothing if it can't go on later. Then `resumeDownloadFromResumeData` |
| Progress | `WKDownload` has an `NSProgress`. Read it about twice a second while something downloads |

### Suggested design

- **A new box, Downloads** (`src/downloads.rs`), owns the list. WebKit stays behind a trait, with a channel of events, like pages. Tests then need only a fake.
- **`core/downloads`:** `getDownloads`, `startDownload`, `pauseDownload`, `resumeDownload`, `cancelDownload`, and `showDownloadInFinder`. Mods never open a file, because that could run it.
- **Events:** `download.onFinish` and `download.onFail`, as in [the table](#all-events). Progress isn't an event. Publish a change instead, so that views draw again.
- **The shipped `downloads` data mod** remembers finished ones. The box itself knows only those since the start.
- **Save unfinished files in the data folder,** and move them to Downloads when they are complete. Then a file that looks complete always is. Delete the rest when quitting.
- **Which folder:** the plan says one setting, but there is no settings file yet. Start with `~/Downloads`. macOS may ask you once whether the app may use it.

### Easy to get wrong

- **Mark files as downloaded** (`com.apple.quarantine`), or macOS may not check programs before they run. First see whether WebKit already does it.
- **Never replace a file.** Choose another name, and move in a way that fails if the name was taken meanwhile. Clean the name that the website suggests: no `/`, no dot at the start, not too long.
- **A folder on another disk** can't be moved to. Copy, and not on the window's thread.
- **A new tab that only led to a download** stays empty. Close it.
- **A website can start many at once.** Set a limit.
- **Loops:** a mod that starts a download in `download.onFinish` needs the same protection as pages. A chain that ends after 10 seconds would let a slow queue go on.
- **"Download Linked File" in WebKit's right-click menu** seems to need a private interface.

### Try first

A small program with a local web server: does pausing also report a failure, does resuming ask for the path again, does the half-finished file stay where it was, and does WebKit mark the file as downloaded?

## Later: the idle event

**`browser.onIdle` is put off.** It isn't needed yet: `runActionLater` covers slow work that should happen now and then. It was written and tested with a fake clock, then removed, so it is small to add again:

- `CGEventSource::seconds_since_last_event_type`, in `objc2-core-graphics`, says how long ago the last key, click or movement was. Use the state `CombinedSessionState` and the event type `u32::MAX`, which means any input. It wasn't tried on a real Mac.
- Look every 30 seconds, and tell data mods once when it reaches 5 minutes. Tell them again only after you have come back.
- It counts input in every app, not only the browser. That is better for slow work than "not using the browser".

## What we built, and what differs

Written while building. Each entry is something that isn't in the plan, or isn't as it says.

### Step 1

| Plan | Built | Why |
|---|---|---|
| A chain of 16 steps "stops" | The **request** of the 16th step is refused, with an error that has the file and line and names the mods | Dropping the event instead would hide it from mods that did nothing wrong, such as `history` |
| Only a limit on steps | Also at most 250 changes in total, after the first step | A mod that opens **two** tabs for each one would otherwise open 65,536 before step 16 |
| Not mentioned | A data mod can change tabs only while one of its actions or events runs. Before, code that nobody waited for could too | Rust couldn't tell what that code came from, so it would escape the limit. Saving already had this rule |
| `openerId` | Also in `getOpenTabs()`, for views | It is a fact about the tab |
| Events for a stopped mod wait | Also for a busy one, with the same limit of 1,000 | Otherwise the queue of a slow mod could grow without end |

**Measured** in a release build, in a test window, with the shipped mods and all drawing: the first event reaches a mod 24 ms after the request. With 100 tabs closed at once, the first takes 0.3 s and the last 0.6 s. Most of that is closing the tabs and drawing, so this is an upper limit. A query alone took 1 to 2 ms.

### Step 2

| Plan | Built | Why |
|---|---|---|
| `wait(milliseconds)` | At most 9,000 | An action or event is stopped after 10 seconds, so a longer wait can never finish. A timer of minutes needs something else. See step 7 |
| Not mentioned | Options that don't exist, such as `{ shown: false }`, are an error | Nobody would notice a misspelled one |
| Not mentioned | `openTab` returns the ID before the tab exists | Requests run after the click. `getOpenTabs()` has the tab a moment later |
| Not mentioned | A background page gets the size of the pages that are open | It had no size, so websites could choose their layout for a phone. Checked in the real app: 1,272 points wide, and `document.visibilityState` is `hidden` |
| The first frame has a tab | It can have none | `tab-opener` answers just after the window opens. Views must handle `getShownTab()` being `null`, which was already the rule |

**Found while testing:** in a window that starts without tabs, nothing had the keyboard, so even Cmd+T did nothing. Until now Rust always opened a tab first, which hid this. The window now takes the keyboard when it opens.

### Step 3

| Plan | Built | Why |
|---|---|---|
| The shipped copy runs after two freezes of yours | Also after one, if a new view freezes while it is tried out | It never worked, so starting it again makes no sense |
| Not mentioned | The shipped copy runs until you save yours, or the browser starts again | Saving is how you say that it is fixed |
| A menu bar item | Also an argument, `--without-your-mods`, and an item to go back, **Restart With Your Mods** | The menu item uses the argument. It also helps if the browser doesn't open at all |
| Not mentioned | In that mode, types for `check` still list your mods | Otherwise `check` would report errors that aren't there, just when your agent is fixing them |

**Tried in the real app:** with `while (true) {}` in your copies of all three shipped data mods, the shipped ones took over, and the window said which. The restart was tried with a temporary timer instead of a click on the menu item, because the click needs a permission on the laptop.

**A limit that stays:** data mods run on the window's thread. Each endless loop blocks the window for 5 seconds, twice for each mod, so three broken mods cost about 30 seconds before everything works. Moving them to a thread of their own would fix that.

### Step 4

Nothing in `layout.json` ever said "place", so old files need no change. The reports now say `in the panel "first"`. One word stays: the `place` that a `mod.json` may suggest, such as `left`, which isn't built. It is a side of the window, not a panel.

### Step 5

| Plan | Built | Why |
|---|---|---|
| Not mentioned | **Your own `layout.json` needs a line for `address-bar`.** Without it there is nowhere to type an address, because the Rust menu had the only field | The browser never edits your layout |
| Not mentioned | `localhost`, `.local` names and number addresses open with `http://`, everything else with `https://` | Computers at home rarely have a certificate |
| Not mentioned | A click selects the whole address, after the mouse button is let go | If it happens earlier, the same click puts the cursor somewhere and the selection is lost |
| Not mentioned | Back and forward always look usable | Mods can't see yet whether there is anything to go back to |

`Popover` is drawn above the page area, also outside its own panel. Its source uses the same layer and the same blocking of clicks as the Rust menu, which worked above live pages. Nobody has clicked it above a live page yet, because the pictures an agent can take have no web page in them.

**Not done:** "can be used for a day without the Rust menu" needs a person and a day.

### Step 6

| Plan | Built | Why |
|---|---|---|
| Rust's default for a link is "here" | "Here", or a new tab if the website made the link that way (`target="_blank"`) | That is what happened before. Otherwise every such link would have changed |
| Not mentioned | The question has `defaultWhere`, `"here"` or `"newTab"` | So that a mod that only changes the address can leave the rest as it was |
| Only clicks on links | Also Enter on a link, and a click that a script of the website makes up | WebKit doesn't tell these apart. They count as the left button. They don't reset the loop guard, so a website can't help a mod get past it |
| Not mentioned | A link such as `mailto:` isn't asked about, and opens Mail as before | No mod could send it anywhere else. WebKit stops doing this by itself once someone decides about links, so the web engine box does it now |
| Not mentioned | A link that should download isn't asked about either | It isn't a place to go to. See step 7 |
| `page.onLoad` has `{ tabId, url }` | Also `title` and `milliseconds` | "How long did each page take" in [step 8](#step-8-the-test-new-features-no-rust-s) can't be answered without it, and `history` needs the title |
| `page.onNavigate` | Also when a website changes its address without loading. Not when it reloads, or when a tab from before a restart loads at its old address | Many websites never load a second page. `history` would otherwise save every open tab again at each start |
| Slow mods are ignored after 150 ms | And listed as a problem. Not if the mod never got the question, because another one blocked everything | You should know why a rule didn't work |
| If things changed meanwhile, yours stays | Also: a shortcut such as Cmd+W ends the wait at once, with Rust's default | Otherwise a second Cmd+W did nothing if it came too soon. A test found this |
| Navigation carries its cause for a while | For 10 seconds after a mod sent a page somewhere | Nothing says for sure why a page goes somewhere. A slower circle isn't caught, but does little harm |
| `history` saves every page | The newest 5,000, with `visits({ search, limit })` and an action `forget({ url })` | Mods get at most 10,000 items at once, and history should be possible to delete |

**A new window for a link loses two things** if a mod chose it: the website that you came from isn't told to the new page, and the two pages can't talk to each other. A link that a website itself opens in a new tab keeps both, unless a mod answers otherwise.

**Measured** in a release build, in a test window: a link that `tab-organizer` decides about waits 0.03 ms. One visit costs 13 ms with saving and drawing, and 20 ms with a full history of 5,000 visits.

**Tried on real WebKit:** clicks were made inside the process and sent to a real page, in a small test program and in the app itself. Cmd, Cmd+Shift, the middle button, links in frames, links to new tabs, `window.open`, back, a page that can't load, and an address that changes without loading all arrive as they should. Apple doesn't document the numbers of the mouse buttons, so they were measured: 1, 2 and 4 for left, right and middle.

**Titles that are missed:** a website that changes its address without loading gives no sign when its title is ready. Such a visit gets its title only if it is the last one in a tab that closes. The address is always saved.

**Not done: data mods on their own thread.** gpui-shell runs its JavaScript only on the window's thread, so this needs a second JavaScript engine with its own copy of `core/tabs`, time limits and reloading. The [rule for when to do it](11-data-mods-plan.md#later-off-the-ui-thread) is that normal work makes the window stutter, and the measurements above say it doesn't. Until then, an endless loop still blocks the window for 5 seconds, and a link that waits then opens the default way.

### Step 7

**Downloads aren't built.** See [Later: downloads](#later-downloads).

All examples are in [`examples/what-mods-can-ask-for`](../examples/what-mods-can-ask-for).

#### Page

- `core/page` has `findInPage(tabId, text, { backwards, caseSensitive })` and `setPageZoom(tabId, zoom)`. A zoom lasts for that tab until the browser quits.
- **Finding tells a mod something about a page:** whether a text is in it. A mod could ask many times and learn more. We accept that, because page search can't work without it.

#### Permissions: network, files, clipboard, notifications

| Plan | Built | Why |
|---|---|---|
| You approve it once | The window asks at the top, above everything that mods draw: **Allow** or **Not now**. "Not now" lasts until the browser quits | A mod can't draw over the question or click it |
| Not mentioned | Shipped mods may do what they need without asking. Your own copy of one may not | They are part of the browser |
| Not mentioned | You are asked again if a mod needs more, and not if it needs less | |
| Not mentioned | A mod never gets a folder that holds your setup, or is inside it | It could give itself anything, or change other mods |
| Not mentioned | "Ask Again What Mods May Do" in the menu bar takes everything back | There was no way to change your mind |

- `needs` can be `network:<host>`, `files:<folder>`, `clipboard:read`, `clipboard:write` and `notifications`. A name with no meaning is an error.
- `fetch` and `fs/promises` are gpui-shell's own. Only its messages are changed, because they told people to edit a file that our mods don't have.
- What you allowed is in `permissions.json` beside the saved data, not in your setup folder, so it isn't shared with your mods.
- **It is remembered by the mod's name, not its code.** A mod that you allowed keeps that when its code changes, also if someone else changes it. Asking at every save would make writing mods impossible.
- **A mod with a website can send it what it knows,** such as your open tabs. The question says so.

#### Panels

| Plan | Built | Why |
|---|---|---|
| Show, hide, resize | `core/panels`. Showing can also put the cursor in the first text field | A command palette is useless without it. This was the missing "a mod can't focus a text field", solved without a patch, as planned |
| Draw above the page | `"floating": { "width", "height" }` in `layout.json` | The layout decides where things are, not the mod |
| Not mentioned | A row or column in which everything is hidden takes no space | Otherwise an empty strip stayed |
| Not mentioned | Letting go of a dragged line draws every mod once | They can read the sizes now |

**Seen in the real app:** the command palette over a live website.

#### Menu bar and timers

| Plan | Built | Why |
|---|---|---|
| `menuBar`: add items | A data mod lists `menuItems: { "Name": "action" }` beside its actions. They are in a menu "Mods" | There is nothing to add or remove while running, and they go when the mod goes. In a menu of their own, they can't pass for the browser's |
| "`wait` covers timers" | Also `runActionLater(milliseconds, action, arguments)`, up to 30 days | `wait` takes at most 9 seconds, so nothing could happen every few minutes. Asking again for the same thing moves it, so there are never two |

- `runActionLater` counts as a new beginning after a minute or more, so a mod can repeat something forever. Faster than that, the [loop guard](#rules) stops it.
- It is forgotten when the browser quits. If the data mod is stopped or broken at that moment, the action waits until it runs again.
- A timer begins at `browser.onStart`, so a mod that you add while the browser is open needs a restart, or an action that starts it.

#### Not tried for real

- **A notification from macOS.** Only tested with a fake, because the first one makes macOS ask you a question.
- **Choosing an item in the menu "Mods" with the pointer.** Tests run what it would run.
- **The GitHub example against GitHub.** `fetch` was tested with a server on this Mac.
- Finding and zooming in a real page. The calls compile against WebKit, and tests use a fake page.

### Step 8

| Ask for | Result |
|---|---|
| Reopen the last closed tab | Shipped, in `history` and `vertical-tabs` |
| Close tabs not viewed for a week | Example `tab-cleaner` |
| At most 20 tabs | Works, in a test |
| Links to other sites in the background | Works, in a test |
| History with search, export to a file | Example `history-panel` |
| How long pages took | Works, in a test |
| A command palette | Example `command-palette` |
| Downloads beside the page | **Doesn't work.** See [Later: downloads](#later-downloads) |
| GitHub pull requests beside the page | Examples `github-pull-requests` and `pull-requests-panel` |

**The same person wrote the browser and these mods.** The plan asks for an agent that sees only the setup folder and the skill. That is still to do.

Writing them showed two limits: a data mod can't read another one, so the export is a view, and a query can be read only while drawing, so the export starts from `render()`.

## Decisions

Nothing is open for steps 1 to 8.

| Question | Decided |
|---|---|
| May the shipped mods be the way out when yours are broken, instead of a Rust screen that lists tabs? | **Yes.** It changes [ARC-2](01-architecture.md), see [step 3](#step-3-a-way-out-when-your-mods-are-broken-s). A release must test every shipped mod |
| Is a 5 second freeze acceptable until data mods have their own thread? | **Yes, for now.** Not for mods from people you don't know |
| May we patch gpui-shell, if focusing a text field fails without it? | Decide it with the [shortcuts](#later-shortcuts) |
| May mods send each other events? | [Later](#later-events-from-mods), when a mod needs it |
