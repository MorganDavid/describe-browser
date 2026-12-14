# 17. Site icons: plan

Written on 14 December 2026, and built on the same day. The [decisions](#decisions) that were still open follow the suggestions.

**The goal: every tab shows the icon of its website, also right after a restart.** Any view mod can draw one with a single line, and never has to think about loading, saving or missing icons.

## Progress

| Step | Size | Status |
|---|---|---|
| 1. [Find, download and draw icons](#step-1-find-download-and-draw-m) | M | **Done** |
| 2. [Keep them after a restart](#step-2-keep-them-after-a-restart-s) | S | **Done** |

## What a mod writes

```js
import { SiteIcon } from "core/ui";

ListRow.new(id).start(SiteIcon.new(tab.url)).label(tab.title)   // 16 × 16
SiteIcon.new(tab.url).size(20)                                  // larger
```

It takes the full address of the page. Not the domain, because Google Docs and Sheets have the same domain and different icons. Not the address of the icon either, because a mod doesn't know that.

## What you see

| You see | When |
|---|---|
| **The icon** | We know it. An old one stays while the page loads again |
| **A gray box** | We don't know it yet, but it is on its way: the page is loading, or its icon is being downloaded |
| **The first letter of the website** | There is nothing to wait for: the website has no icon, the download failed, or the page hasn't been open since this was built |

- All three have the same size, so nothing moves when one replaces another.
- The gray box doesn't move or blink, and has a colour of the theme.
- **It can't stay gray forever.** It ends when the page fails or closes, and a download gets at most 15 seconds.

## How it works

```mermaid
flowchart LR
    page["The web page"] -->|"1. its icon links"| engine["Web engine"]
    engine -->|"2. this page has these icons"| icons["Site icons (new)"]
    icons -->|"3. download, once"| website["The website"]
    icons -->|"4. save"| storage["Storage"]
    icons -->|"5. changed"| notifier["Change notifier"]
    mod["vertical-tabs"] -->|"SiteIcon.new(tab.url)"| component["Styled components"]
    component -->|"icon, gray or letter?"| icons
```

1. You open a page. `SiteIcon` draws a gray box.
2. When the HTML is there, a [small script](#the-small-script) reads the page's icon links. It doesn't wait for pictures and ads.
3. The box Site icons chooses the best link, or `/favicon.ico` if there is none. If it has that icon already, it is done. Otherwise it downloads it.
4. It makes a small PNG of it, remembers that this page uses it, and says that something changed.
5. The tabs are drawn again, now with the icon.

**Drawing never downloads anything.** `SiteIcon` only asks what is known. So a list of 500 bookmarks doesn't contact 500 websites.

### The small script

**It isn't a site mod.** It is a few lines of JavaScript inside the browser itself, which WebKit runs in every page (`WKUserScript`, public API).

| | The small script | A site mod |
|---|---|---|
| Who writes it | We do. It is part of the app | You, or someone else |
| What it is for | Only tells the browser the icon links of the page | Changes how a website looks or works |
| Where you see it | Nowhere: not in the list of mods, and there is no folder | In `mods/`, and in the list |
| Where it runs | On every page, also those in `neverOn` and with **Restart Without Your Mods** | Only on the sites it names |

- It reads `<link rel="icon">` and the like, and changes nothing in the page.
- It runs in a world of its own, so the website can't see or change it.
- It also tells us when the links change later, such as for a count of unread mail.
- Some websites change their address without loading a page, such as when you choose another sheet. Then the new address has the same icon at once, and the web engine asks the script again, in case it has another.

A site mod could do the same job, but then icons would go away when someone turns it off.

### Light and dark

Some websites have two icons. GitHub's is almost black for light mode and white for dark mode, and its page names the one that fits.

- **Pages are told to be dark or light by the theme of the browser**, not by macOS. So the icon fits the tabs.
- When the theme changes, each page that is loaded may name its other icon.
- **An icon that a website has only once can still be hard to see.** The same goes for an SVG with a rule for dark mode inside, because we always draw its normal look.

### What is kept

As in Chrome, in two lists. So a hundred pages with the same icon need only one picture:

| List | Example |
|---|---|
| Pages | this page, in light mode → `https://github.githubassets.com/favicons/favicon.png` |
| Icons | `https://github.githubassets.com/favicons/favicon.png` → the picture, and when it was downloaded |

- **The list of pages knows the mode, and the list of icons doesn't.** Two icons have two addresses, so they are never mixed up. A page that was open in both modes is in the list twice.
- **A tab that isn't loaded has the right icon too**, if its page was open in that mode before. Otherwise it shows the one from the other mode until it loads, because most websites have only one.
- **The last 1,000 pages**, and only icons that one of them uses. Drawing a page's icon counts as using it, so those of open tabs stay.
- **An icon is downloaded again** when you visit a page that uses it and it is more than a week old.
- **Both addresses are saved as a code (a hash)**, not as readable text. Otherwise this would be a second list of the pages you visited.
- **An icon that failed** isn't asked for again within a minute, also if the page names it again and again.

## Secure

Websites choose these addresses and files, so nothing about them is trusted:

| Risk | What we do |
|---|---|
| Following you around | No cookies or logins are sent. Mods never get the picture, its address or the list |
| Very large or slow files | At most 1 MB, 15 seconds and 5 redirects. Pictures of more than 2,048 × 2,048 are refused |
| A file made to break the program that reads it | Only Rust code reads it, away from the UI thread. Only a small PNG that we made ourselves is kept |
| An SVG that loads something else | It can't: it is drawn without access to files or the network |
| An unencrypted icon on a secure page | Refused. Only `https` and `data:` icons are used, and `http` only for a website on your own Mac |
| A page that keeps changing its icon | At most one change a second for each page |

## Fast

- The window never waits for a download or for reading a picture.
- Each icon is downloaded once, also if ten tabs ask for it at the same time.
- Saved icons are read when the browser starts, before the first tab is drawn.

## What changes between the boxes

| Box | What changes at its edge |
|---|---|
| **Site icons** (`src/site_icons.rs`), **new** | The only box that knows icons. Takes what a page says, and answers for an address: the icon, on its way, or none |
| Web engine | Runs the small script. Says when a page starts to load, which icon links it has, and when it fails or closes |
| Styled components | `SiteIcon`, which asks the box Site icons each time it is drawn |
| Storage | Two new tables in `core.db`. This is the first time that an existing database is changed |
| Change notifier | A new key, `SiteIcons`. Data mods and the tab saver ignore it |

**The tab store, saved tabs, `core/tabs` and data mods don't change.** A tab doesn't know its icon.

## Steps

### Step 1: find, download and draw (M)

- The script, the box Site icons, and `SiteIcon`.
- `vertical-tabs` uses it for tabs and pinned tiles, and its own `renderWebsite` goes away.
- **Tried:** icons that are SVG look right, such as that of Hacker News.

| Checklist step | You see |
|---|---|
| `tabs_show_the_icon_of_their_website` | Open github.com: a gray box, and then its icon. A page without an icon has a letter |
| `two_pages_of_one_website_keep_their_own_icons` | Two pages of one website with different icons, side by side |
| `an_icon_fits_the_light_or_dark_theme` | Switch between dark and light: GitHub's icon is white, and then almost black |

Unit tests: which link is chosen, too large, too slow, broken, not a picture, `http` on a secure page, and ten pages that ask at once. In the one test with real WebKit, on the page that is open anyway: the links arrive, and no cookie is sent.

### Step 2: keep them after a restart (S)

- The two tables, and cleaning up what no page uses.
- Tests that a database from before this keeps its tabs, and that its backup can still be used.

| Checklist step | You see |
|---|---|
| `icons_are_still_there_after_a_restart` | Quit and open the browser. Every tab has its icon, also those that haven't loaded |

**In each step:** update [the map](architecture.html) and the [guide for mods](../.claude/skills/change-mod-writing/SKILL.md).

## Not now

- **Icons of pages you have never opened**, such as imported bookmarks. They have a letter.
- **Icons for websites with only `http`.** macOS blocks such downloads by default, so they have a letter.
- **Icons of websites inside your company** that need a login even for the icon. They have a letter.

## Decisions

| Question | Suggestion |
|---|---|
| How does a mod draw one? | **Decided: `SiteIcon.new(tab.url)`**, with the address of the page |
| What does it show while loading? | **Decided: a gray box** |
| Use WebKit's private way to get icons? | **Decided: no.** Only public API |
| Show icons that change, such as a count of unread mail? | **Built as suggested: yes.** The script sees it anyway |
| How many pages are remembered? | **Built as suggested: 1,000.** You first thought of 100 websites. Pages are more, and a picture is only a few KB |
| What does a page show that has never been open? | **Built as suggested: the letter.** Otherwise drawing a list would contact websites |
