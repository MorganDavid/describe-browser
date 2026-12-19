# 13. Site mods: plan

Written on 13 December 2026. The prototype is done, and [its answers](#what-the-prototype-found) changed some of the rules below. The [decisions](#decisions-to-make-first) at the end are yours.

**The goal is a full site mod system, where you make your own mods for websites.** That is the point of this browser. Ad blocking is the first big mod that runs on it, not a separate feature.

**Site mods are on by default.** A mod runs as soon as its folder is there, with the sites its manifest asks for. **The browser shows no UI for this**: no notice and no menu. To stop a mod, remove its folder. [A permission pop-up comes later](#later-a-permission-pop-up).

## Progress

| Step | Size | Status |
|---|---|---|
| 1. [Prototype](#step-1-prototype-s) | S | Done |
| 2. [The site mod system, and making your own](#step-2-the-site-mod-system-and-making-your-own-m) | M | Done |
| 3. [Ad blocking](#step-3-ad-blocking-m) | M | Done. uBlock Origin Lite comes with the browser. **YouTube ads are still open** |
| 4. [Site mods and view mods together](#step-4-site-mods-and-view-mods-together-l) | L | Not started |
| 5. [Site mods from other people](#step-5-site-mods-from-other-people-m) | M | Not started |
| Later: [turning site mods on and off](#later-turning-site-mods-on-and-off) | Not sized | Wanted, but not now |
| Later: [a permission pop-up](#later-a-permission-pop-up) | M | Not started. Must be there before step 5 |

## The idea

A **site mod** changes websites. It is the third type of mod:

| Type | What it does | Where it runs | Can use the network |
|---|---|---|---|
| View mod | Draws part of the window | Our JavaScript engine | No |
| Data mod | Owns data | Our JavaScript engine | No |
| **Site mod** | Changes pages, or blocks what they load | WebKit's processes | **Yes** |

A site mod is an ordinary web extension, plus a `mod.json`:

```text
~/.config/describe-browser/mods/hide-shorts/
    mod.json         { "type": "site" }
    manifest.json    an ordinary web extension, manifest version 3
    style.css
    content.js
```

WebKit runs it, through `WKWebExtension`, which needs macOS 15.4. We don't invent a format, because agents already know this one, and existing extensions use it.

- **No `entry` or `core` in `mod.json`.** The manifest names the files, and a site mod can't import `core/…`.
- **`permissions` in `mod.json` has one value for now**, `site:access:all`, for mods that run on every site. See [permissions](#permissions-in-modjson).
- **No panel in the layout.** Naming a site mod in `layout.json` is an error that says so.
- **It can't freeze the window.** Its code runs outside our process. It can still make a page slow.

## Ad blocking

**Use uBlock Origin Lite, with its own files unchanged, as a site mod on the system from step 2.** Its `mod.json` is `{ "type": "site", "permissions": ["site:access:all"] }`. Its makers keep up with YouTube and with sites that detect blockers, which is most of the work. It already runs in Safari, on the same WebKit, so it has a good chance of working here. Step 1 finds out.

| What | Expected |
|---|---|
| Ordinary ads, trackers and popups | Very good |
| Video ads on YouTube | Usually blocked. This can break when YouTube changes, until the next version |
| Ads inside the video stream, or that look like the site's own content | Often missed |
| Changing a page before the browser reads it | Not possible. [Only Firefox does this reliably](https://github.com/gorhill/uBlock/wiki/uBlock-Origin-works-best-on-Firefox) |

We read its Safari version, 2026.1210.1510, without running it:

| What it has | What that means for us |
|---|---|
| Access to every site | It is the strongest kind of site mod. Nothing asks you first, so only install it from its makers |
| `activeTab`, `alarms`, `declarativeNetRequest`, `declarativeNetRequestWithHostAccess`, `scripting`, `storage`, `unlimitedStorage` | None is on our refused list. `activeTab` adds nothing for a mod that has every site |
| About 118,000 rules on by default: 113,500 block, 3,200 allow, 1,000 redirect | Redirects replace a blocked script with a harmless one, so pages don't break. **Block rules alone would weaken it** |
| Filtering is set to "optimal" only if it has access to every site when it first starts | Give access before starting it, or it stays in the weaker "basic" mode |
| A repair for [a WebKit bug](https://bugs.webkit.org/show_bug.cgi?id=300236), which waits for a window to get focus | We may need to tell WebKit about our window already in step 3 |
| Filter lists inside the extension | Only a new version brings new lists. There were 15 from 30 September to 10 December 2026 |
| Safari 18.6 or newer, says its manifest | It may need a newer macOS than the 15.4 that site mods need |
| GPL version 3 licence | It ships with its licence, and [a note](../licenses/ublock-origin-lite.txt) says where its source is. **Check this before other people get the browser** |

**If it doesn't work**, we build our own: Brave's [adblock-rust](https://github.com/brave/adblock-rust) turns filter lists into WebKit's own content rules. That gives no extension access to your pages. But those rules only block and hide, so YouTube would also need scripts that we add and keep up to date.

**The first version has no controls of its own**: no switch for one site, no count, no choice of lists. If it breaks a page, name that site in `neverOn`.

## The main security facts

Everything else follows from these five.

1. **A site mod allowed on a site can do what you can do there.** It can read the page, see what you type, including passwords, click buttons, and send all of it to any server. We can't allow the reading and stop the sending.
2. **This is a bigger risk than our other mods.** View and data mods get no network, files or page content. A bad one is annoying. A bad site mod can empty an account.
3. **Our protection is therefore the list of sites.** A mod for YouTube must be unable to touch your bank. WebKit enforces this outside the mod's reach, so it is a real boundary, unlike the permissions of other mods. **But the mod writes its own list**, and until there is a pop-up, nobody checks it first.
4. **The agent is not contained by any of this.** It runs as you, so it can change our files. The pop-up will later protect you from mistakes, from surprises and from downloaded code. It won't stop an agent that has been taken over.
5. **Every `--config` folder uses the same logins.** A site mod in a trial setup acts on your real accounts.

## What we checked

**[H]** is in Apple's headers on this Mac. **[S]** is in WebKit's public source, main branch, read on 13 December 2026. The version in macOS may differ, so step 1 tests everything marked [S].

| Question | Answer |
|---|---|
| What may a mod do before we allow anything? | Nothing on websites. Scripts are added only for sites we granted [H] [S]. **We will grant what the manifest asks for** |
| What if we don't answer a request for more access? | It counts as refused [H], after 2 minutes [S] |
| Can it read local files that are open in a tab? | Not by default, and no public setting allows it [S]. It can't open `file:` or `javascript:` addresses either [S] |
| Can it read files outside its folder, through `../` or a link? | WebKit refuses [S]. We shouldn't rely on that alone |
| Can we allow every site except some? | Yes. A refused site wins over "every site" [S] |
| Can a website find out which site mods you have? | Their internal address is random at each load by default [H], and WebKit gives the same error for "not installed" and "not allowed" [S]. **Pages can still notice what a mod changes** |
| Can a site mod read login cookies? | Yes, with the `cookies` permission, for sites it was granted [S] |
| Can it talk to other programs on the Mac? | Only if we pass the messages on [H] |
| Can it skip "its own world" in a page? | Yes. A manifest can ask to run in the page's own world [S] |
| Do a script's errors reach us? | Yes, with the message unchanged [S]. **A website can influence that text** |
| Does a click on a mod's button give access? | Yes, to the tab on screen, if the mod has `activeTab`. WebKit allows this unless we say no [S] |

## Threats and what we do

Risk is how bad and how likely it is **without** the protection.

### A. From the mod itself

| # | Problem | Risk | Protection | What remains |
|---|---|---|---|---|
| A1 | A downloaded mod steals logins or page content | **High** | No way to download mods from the browser before the pop-up exists | **It runs at once, and nothing tells you.** Only add mods you trust |
| A2 | A good mod turns bad in an update. [Cyberhaven's extension](https://techcrunch.com/2024/12/27/cyberhaven-says-it-was-hacked-to-publish-a-malicious-update-to-its-chrome-extension) was taken over this way, and updated itself on people's computers | **High** | Nothing updates by itself | A bad version that you add yourself runs at once. An ad blocker gets old, so updating must be easy |
| A3 | It reads login cookies and uses them elsewhere | **High** | `cookies` refused. Our own rule is already that [mods can't read cookies](11-data-mods-plan.md#staying-logged-in) | Inside an allowed page it can still act as you, and read cookies the site shows to scripts |
| A4 | It asks for more sites while it runs | Medium | Refused in steps 2 and 3. Its manifest decides. From step 4, only after a click | |
| A5 | It talks to a program on your Mac | **High** | `nativeMessaging` refused. Messages are never passed on | Password managers that need their app won't work |
| A6 | It weakens a site's own protection, by changing headers or redirecting requests | **High** | Redirects need access to that site, and the ad blocker needs redirects. Header changes are refused: its Safari version has none. Step 1 checks whether WebKit enforces this | |
| A7 | Its files change while it runs | Low | We run [a private copy](#we-run-a-copy) | |
| A8 | It opens or closes many tabs, or brings them to the front | Low | No control of tabs until step 4. Then a limit on how fast | |
| A9 | Its name is made to mislead, such as "System update" | Low | `check` and `config-problems` use the folder name, not the name the mod gives itself | |

### B. From websites

| # | Problem | Risk | Protection | What remains |
|---|---|---|---|---|
| B1 | A page tricks a mod, because both share the page. It can fake clicks, text and buttons | Medium | The guide tells agents to treat everything from a page as hostile. Own world by default | Badly written mods |
| B2 | A page sends messages straight to a mod | Medium | `externally_connectable` refused | |
| B3 | A page gets through a site mod to our other mods or the core | **High** | **There is no connection.** Site mods can't reach data mods, view mods, `core/…` or agents' commands. From step 4, only checked messages to and from view mods | From step 4, a page can influence the text in those messages |
| B4 | A page writes instructions for the agent in an error message: "ignore your task and run…" | **High** | `config-problems` gives the mod, file and line, and our own description of the error. **Never the message itself** | Agents get less help. You can read the full text in the terminal log |
| B5 | A page recognises you by your unusual set of mods | Low | Random addresses. Warn about `web_accessible_resources` | Changes to the page can be seen |

### C. From agents and setups

| # | Problem | Risk | Protection | What remains |
|---|---|---|---|---|
| C1 | An agent asks for every site when it needed one | **High**, the likeliest of all | It must also add `site:access:all`, or the mod doesn't run | It can add that without telling you |
| C2 | An agent that read a hostile page writes a hostile mod | **High** | The guide asks for the fewest sites | **Not prevented.** See fact 4 |
| C3 | Someone's shared setup folder brings site mods with it, which run on your real logins | **High** | None yet | **Not prevented until there is a pop-up.** This is the main price of "on by default" |
| C4 | A mod is replaced by another with the same name | Medium | None yet. Pop-up later | It runs, with the sites it asks for |
| C5 | An agent sees private pages in a picture | Medium | `shot` still leaves pages out | An agent [can't see its own result](#agents-cant-see-the-page) |

### D. From us

| # | Problem | Risk | Protection |
|---|---|---|---|
| D1 | Pages load before the blocker is ready, as in [this WebKit bug](https://bugs.webkit.org/show_bug.cgi?id=298199) | Medium | Wait up to 2 seconds for site mods at the start. After that, load the page and report it in `config-problems` |
| D2 | A private tab leaks to a site mod | Medium | There are no private tabs yet. WebKit's setting for this stays off |
| D3 | A bad mod makes a site unusable, and you can't get out | Low | Remove its folder. **Restart Without Your Mods**, which exists already, leaves out your site mods too |
| D4 | An error in how we use WebKit's API opens access to every site | **High** | Never use the setting that skips permission checks. [Tests](#tests-that-must-exist) for each refusal |

## The rules

### Permissions in `mod.json`

**This is the start of a permission system for all mods.** It has one permission for now:

```json
{ "type": "site", "permissions": ["site:access:all"] }
```

| `mod.json` | `manifest.json` asks for | What happens |
|---|---|---|
| No permission | Named sites, such as youtube.com | Runs on those sites |
| No permission | Every site | **Doesn't run.** The error says to name the sites, or add `site:access:all` |
| `site:access:all` | Every site | Runs on every site |
| `site:access:all` | Named sites | Runs on those sites only. `check` says that the permission isn't needed |
| Any other permission | | Doesn't run. The error names the permission |

- **Each file has its own job.** `manifest.json` says which sites, for WebKit. `mod.json` says how much our browser lets the mod have. A mod gets only what both allow.
- **It gives nothing by surprise.** A mod, or an agent writing one, must ask for every site on purpose, in a place that is easy to review.
- **It isn't your approval.** The mod writes it itself, so it doesn't stop a malicious mod. [The pop-up](#later-a-permission-pop-up) will show these permissions and ask you.
- **"Access" means reading and changing pages**, and a mod can send what it reads elsewhere. WebKit has no read-only access.

**To think about later:** permissions for named sites and for changing pages, blocking without reading, permissions for view and data mods, and one way to write them. The [mod language](06-mod-language.md#permissions) document uses names like `tabs.read`, with dots.

### What is allowed

A permission we don't know is refused, with an error that names it. We pass on only what we checked, not whatever the manifest says.

| Group | Permissions | When |
|---|---|---|
| **Fine** | `storage`, `unlimitedStorage`, `alarms`, `scripting` | Step 2. They add nothing beyond the allowed sites |
| **Blocking** | `declarativeNetRequest`, `declarativeNetRequestWithHostAccess` | Step 3. No header changes |
| **Wide access** | Every site, such as `<all_urls>` or `*://*/*`, and very broad patterns such as `*://*.com/*` | Step 2. Needs `site:access:all` in `mod.json` |
| **Needs a click** | `activeTab`, `contextMenus`, `clipboardWrite` | Step 4. Until then they are not granted, but the mod still loads |
| **Left out** | `fontSettings`, `menus`, `notifications` | Not planned. They are not granted, but the mod still loads, so that extensions from other people run without them |
| **Shows where you go** | `tabs`, `webNavigation`, `webRequest` | Step 4 |
| **Refused** | `cookies`, `nativeMessaging`, `externally_connectable`, `file:` | No plan to allow. Each needs its own decision |

Running in the page's own world is allowed, and `check` mentions it. Plain `http:` sites need to be named, because anyone on the same network can change those pages.

### When a mod changes

| What happened | What the browser does |
|---|---|
| A new site mod | Runs it |
| Its code, sites or permissions changed | Runs the new version. Live reload is the point of this browser |
| The new version has a mistake | Keeps the old one running, and reports it in `config-problems` |
| The mod is removed | It stops. What it saved is kept for when it comes back |

### We run a copy

Data mods already run from a copy. Site mods do too, so WebKit never sees a half-saved mod. The pop-up will need this as well: what you approve must be what runs.

1. Copy the folder to a new private folder. Refuse links, unusual files, and more than 10,000 files or 200 MB.
2. Read `manifest.json` and `mod.json` from the copy, and refuse what is [not allowed](#what-is-allowed).
3. Give WebKit the copy, and access to the sites in its manifest.

### What we save

In `core.db`, for each setup: the mod's name and a random ID. The random ID is what WebKit stores the mod's own data under, so it must stay the same.

Each setup also gets its own WebKit storage for extensions. **Logins stay shared**, see [fact 5](#the-main-security-facts).

## How this fits the hooks plan

**Decided: only site mods run code in pages.** The [hooks plan](12-hooks-plan.md#later-what-mods-can-ask-for) says so too, and calls them user scripts. Two ways to do this would mean two sets of permissions, and the weaker one would decide how safe we are.

That plan may also give data mods network access. Then fact 2 and protection B3 need care: a data mod that gets page text *and* has network access is as powerful as a site mod, without a list of sites. So if site mods may ever send something to data mods, it needs its own design: named messages with a fixed shape, allowed for that pair of mods, and treated as hostile text.

## Black boxes

```mermaid
flowchart LR
    finder["Mod finder"] -->|"what is installed"| reload["Live reload"]
    reload -->|"site mod saved or removed"| sites["Site mods (new)"]
    sites -->|"run this copy, with this access"| engine["Web engine"]
    engine -->|"started, failed, error at line"| sites
    sites <-->|"its random ID"| storage["Storage"]
    sites -->|"what is wrong"| problems["Problem list"]
```

**A new box, Site mods**, in `src/site_mods.rs`. It alone decides what a site mod may do, and it hides copying and reading permissions. The web engine only does as it is told. So every security decision is in one file that can be tested without WebKit.

| Box | What changes at its edge |
|---|---|
| Mod finder | Reads `settings.json` for two boxes. A third type, `Site`. `entry` and `core` are only for the other two. It notices changes to every file of a site mod, not only `.js` and `.json` |
| Web engine | A second, separate set of functions: `run_site_mod`, `stop_site_mod`, `let_pages_load`, `leave_sites_alone`. It sends events back. `WebEngine` and `WebPage` don't change, but pages wait until they may load |
| Live reload | Tells the new box about saved and removed site mods, and gives it the text of `settings.json` |
| Storage | Saves and loads the random ID of each site mod |
| Problem list | One more thing a problem can be about: a site mod |
| Layout | An error for a site mod in `layout.json` |
| Core API | **Nothing until step 4.** Site mods have no connection to it |

In step 4 the browser box also changes: the web engine needs a copy of the list of tabs, because WebKit wants answers at once, and requests such as "close this tab" come back as events. The tab store stays the only owner.

## Steps

### Step 1: prototype (S)

A throwaway program, outside `src/`, with a login to a test account only. It must answer:

| Question | If the answer is bad |
|---|---|
| Does a mod from a folder change a page, in a window like ours? | Stop. Consider plain user scripts |
| Are sites that weren't allowed really untouched, also in frames, after redirects and in windows opened by a page? | **Stop until it is solved.** The design rests on this |
| Is everything marked [S] above true on this macOS? | Add our own protection for that point |
| Do redirect and header rules need access to the site? | Refuse such rules ourselves |
| Does stopping and starting a mod update open pages, or is a reload needed? Are scripts added twice? | Tell people to reload |
| Can we tell when block rules are ready? | Open a test page that is never shown, and wait for it |
| Does uBlock Origin Lite work, from its Safari version? Try YouTube, a news site and an ad-block test page, and compare with Safari | Build [our own](#ad-blocking) |
| Does blocking work on the first page after a cold start? Must we tell WebKit about our windows and tabs for that? | Wait for it, or reload that page |
| How much memory and start time does each mod cost? | Set a limit |

**Done when** each has an answer in this document.

#### What the prototype found

Tried on 13 December 2026 with macOS 27.2.1, with two local sites. The program was thrown away.

| Question | Answer |
|---|---|
| Are sites that weren't allowed untouched? | **Yes**, also in frames, after a redirect and in windows that a page opened. A refused site wins over "every site". Pages from a file are untouched too |
| Do block rules follow the allowed sites? | **No. They work on every site, even on a refused one**, whatever the manifest says. Redirect rules do need access to the site, and even that doesn't help for a refused one. So both blocking permissions need `site:access:all`, and "never on these sites" needs a second protection |
| Can block rules be kept away from a site? | Yes, with the standard rule `allowAllRequests` for that site. The prototype used a private switch, which we left out |
| Do header rules work? | Those that change a request do. Removing a site's content security policy had no effect. WebKit has no way to turn them off, so we refuse them in the mod's rule files. **A mod that may redirect can still add one while it runs** |
| When are rules active? | With 113,000 rules, 1.0 to 1.6 seconds after they change, and at once when they stayed the same. The real rules of uBlock Origin Lite need 1.3 seconds even then. The prototype changed them at each start, so it seemed slow every time. WebKit doesn't say when |
| Are mistakes in rule files reported? | **No.** WebKit ignores the whole file, or the rule. We check them ourselves |
| Must WebKit know about our tabs? | **Yes, or a mod's scripts in pages can't talk to its background code** ("Tab not found"). Then a mod may also move a tab to another address, unless our tab refuses it. Addresses of sites without access stay hidden |
| Does a new version change open pages? | Yes, at once, without a reload. Styles are replaced. **Scripts run again in the same page**, so mods must allow for that |
| What do errors look like? | The message, and then the file and line: `Error: text from the page (content.js:4:45)`. Errors logged with `console.error()` look the same |
| What if the background code is broken? | WebKit reports that it failed, and never says that it is ready |
| What about private pages? | WebKit leaves them out, unless a setting is on that we never touch |
| Do a mod's styles work on every page? | **No.** WebKit leaves them out in a page that has a doctype and no style of its own. Almost every real page has one |
| Does uBlock Origin Lite work? | **Yes**, tried in step 3. All of its permissions are allowed |

### Step 2: the site mod system, and making your own (M)

You or an agent write a site mod in the mods folder, and it runs.

- The new box and the private copy. No UI.
- Mods for the sites they name, or for every site with `site:access:all`, and the permissions marked "fine".
- Live reload. **Open pages aren't reloaded by themselves**, because you could lose what you typed. They change when you next reload them.
- `check` and `config-problems` report manifest mistakes, refused permissions, and errors with file and line.
- On macOS older than 15.4, `config-problems` says that site mods need a newer version. Everything else works.
- The [mod-writing skill](../.claude/skills/change-mod-writing/SKILL.md) explains site mods, asks for the fewest sites, and warns about text from pages.
- A checklist step in `test-config/` with an example site mod, and a test that does it.

**Done when** you ask an agent to hide Shorts on YouTube, and see it work after a reload. A second site isn't changed, and all tests below pass.

**What turned out differently:**

- **Open pages do get the new version at once**, as the [prototype](#what-the-prototype-found) showed. Nothing is reloaded, so nothing you typed is lost.
- `*://youtube.com/*` only means `https`, with a warning. Plain `http` needs to be named.
- What a removed mod saved is kept, with its random ID, so that a mod that comes back still has it.
- `check` doesn't look at the types in a site mod's code, because it runs in websites.

### Step 3: ad blocking (M)

- `declarativeNetRequest` with block, allow and redirect rules.
- Access is given before a mod starts, and the first page waits for site mods, up to 2 seconds.
- uBlock Origin Lite as a mod, with `site:access:all`, [without controls of its own](#ad-blocking).
- **"Never on these sites"**: a list in `settings.json`, which wins over every mod. Good for banks. Check that it also stops block rules, not only scripts.
- A checklist step in `test-config/`, with a test that does it, on a local page with a pretend ad.

**Done when** ads are blocked on the first page after opening the browser, YouTube plays without ads as well as in Safari with the same blocker, a site on your "never" list is untouched.

**What is there:**

- Ads are blocked on the first page with small lists, and with 113,000 simple rules. Pages wait for mods to load, at most 2 seconds. WebKit keeps what it made of the rules. **After rules change, pages can have ads for some seconds**, until WebKit has prepared them again. It doesn't say when, and we don't try to find out.
- **uBlock Origin Lite comes with the browser**, and is on from the start. `get-ublock-origin-lite.sh` downloads one exact version and checks it, and `run.sh` puts it in the app. To update it, change the version and the checksum there. It also runs after "Restart Without Your Mods".
- **What it costs:** about 75 MB of memory, and about 11 seconds of processor time after each start. While nothing happens, almost nothing, because the browser doesn't watch the files of shipped site mods.
- **It works** (version 2026.1210.1510, tried on 14 December 2026). adblock-tester.com gave 91 points instead of 41, and the ad spaces of CNN and Speedtest were gone.
- The list is `{ "siteMods": { "neverOn": ["mybank.com"] } }`, and means subdomains too. **With a mistake in `settings.json`, the list before it stays. If the browser starts with one, no site mod runs.**
- Rule files with a mistake or a header change are refused, with the file and the number of the rule.
- **Only documented parts of WebKit**, and standard rules. On a site from the "never" list, Apple's site permissions stop scripts, and an `allowAllRequests` rule in every rule list of the copy stops blocking.

**What isn't:**

- **With uBlock Origin Lite, pages can have ads for 4 to 5 seconds after each start.** WebKit needs 1.3 seconds for its 117,669 rules, also when they stayed the same. The rest comes from its own code, which loads its lists again at each start because of [a WebKit bug](https://bugs.webkit.org/show_bug.cgi?id=300236).
- Whether YouTube plays without ads is open: the video we tried had none without uBlock either.
- The "never" list is about the page you are on. Inside that page, a frame from another website still gets scripts, but no blocking. The frame can't read the page around it.
- A mod that turns off all its rule lists and adds rules while it runs can still block on a "never" site. It can't read or change the page there.
- **WebKit forgets which rule lists are on** (seen on macOS 27.2.1). If a mod turns one list on or off, the next start only has the lists that it ever turned on or off. So a mod that does this must check all its lists at each start.
- A WebKit bug can [crash the browser](https://bugs.webkit.org/show_bug.cgi?id=305585) on macOS 26 if a mod with rules stops just after it started, says DuckDuckGo, which waits 3 seconds. We saw no crash on macOS 27.2.1, and don't protect against it.

### Step 4: site mods and view mods together (L)

**A site mod never draws in the browser window.** It works only inside pages. Buttons, popups and settings in the window belong to a view mod, which talks to the site mod through the core.

- A view mod can list site mods, and [turn them on or off](#later-turning-site-mods-on-and-off).
- A view mod and a site mod can send each other named messages with a fixed shape. For example, a button says "hide Shorts", and the site mod answers "12 hidden".
- **Everything from a site mod is treated as hostile text**, because a page may have influenced it. The core checks the shape, and which mods may talk to each other.
- A click on a view mod's button can give a site mod access to the tab on screen, until it moves on. The core must see a real click. A view mod can't just call a function.
- Reading and controlling tabs, with limits. Addresses of other tabs are private, so they need their own permission.
- Still open: [extensions that bring their own popup](#decisions-to-make-first), such as uBlock Origin Lite. Those are web pages, which a view mod can't draw.

### Step 5: site mods from other people (M)

**Needs [the pop-up](#later-a-permission-pop-up) first**, because this is how strangers' code gets in.

- `browser add` [for site mods](06-mod-language.md#sharing-mods), from a Git repository at an exact commit. It shows the sites and permissions first.
- Updating shows what changed in access and which files changed, then asks.
- Downloaded ones are always pinned, even for named sites.
- **No installing from the Chrome Web Store**, and no updates by themselves.

## Later: turning site mods on and off

**You will want to turn a site mod off and on again without removing its folder.** Decided on 14 December 2026: it comes later, and nothing is built for it now.

Today there are only two ways to stop one:

- Move its folder out of `mods`. That doesn't work for a mod that ships with the browser.
- Name sites in `neverOn` in `settings.json`. That stops every site mod there, not just one.

**It matters most for uBlock Origin Lite, which ships with the browser.** You can't remove it, and "Restart Without Your Mods" keeps it running.

Still to decide, when we build it:

| Question | Why it matters |
|---|---|
| Where is the switch: in `settings.json`, in the [list of mods](16-installed-mods-list-plan.md), or both? | That list only shows mods in its first version |
| Is it also possible for one site, such as "no ad blocker here"? | `neverOn` covers only all site mods together |
| Does what the mod saved stay while it is off? | Otherwise it starts from nothing when you turn it on again |
| Do open pages change at once? | Styles and scripts that already ran may stay until a reload |

## Later: a permission pop-up

The first version turns mods on by itself, and nothing tells you. Later, **nothing should run on a website until you allow it.** WebKit has no pop-up for this, so we make it. It makes C3 safe, and helps with A1, A2, C1 and C2.

**Where permissions come from doesn't change:** `manifest.json` and `mod.json` say what the mod wants, the browser's own data says what you allowed, and WebKit enforces it. Your answer is never saved in the mod's folder or in `mod.json`, because then a mod could bring its own approval.

### What it looks like

```text
Allow "hide-shorts" to change websites?

It can read and change everything on:
    youtube.com

That includes what you type there, and it could send it elsewhere.

                              [ Don't Allow ]  [ Allow ]
```

For wide access, the second line becomes: **"every website you visit, including banks and email"**. "Don't Allow" is always the default button, and "Allow" needs a click. VoiceOver must be able to press it too.

### When it asks

| What changed | What happens |
|---|---|
| The code of a mod for named sites | Runs at once. Live reload is the point of this browser |
| More sites or permissions | The old version keeps running with its old access, and we ask |
| Fewer | Applied at once, without a question |
| **Any file of a mod with wide access** | **Pinned: the old version keeps running, and we ask** |
| The mod is removed | It stops, and its approval is forgotten |

### What it needs

- Approvals in `core.db`, separately for each setup, with a fingerprint (SHA-256) of every file of a pinned mod.
- Mods that you already use when the pop-up arrives: ask once for each.
- Pinning would ask at every save of your own mod for every site, such as dark mode. Solve this first, for example by pinning only downloaded mods.

| Problem | Protection |
|---|---|
| A question can be covered, faked or clicked by a mod | The [protected layer](01-architecture.md#what-the-core-draws) isn't built. Use a native macOS alert |
| You are typing in a page when the question appears, and a key press allows it | No key allows it, and "Allow" works only after a second. **GPUI's own prompt isn't safe here:** it is a native alert, but it gives the keyboard to the button that isn't "Cancel", so Space would press "Allow" (read in gpui-pre-macos 0.3.16). We make our own alert |
| So many questions that you stop reading | One at a time, only when access grows. After "Don't allow", it isn't asked again until the mod's access changes |

### Its tests

None needs WebKit.

1. Before you allow a mod, and after "Don't Allow", nothing runs.
2. More access in a new version: the old version keeps running, with the old access.
3. One changed byte in a pinned mod needs a new approval.
4. A setup folder copied from someone else starts with every site mod off.
5. While the question is open, Space, Return and Escape never allow anything.

## Agents can't see the page

`shot` leaves web pages out, on purpose, so an agent writes a site mod without seeing the result. It can read a public page itself, but not one behind a login. You will need to describe what is wrong, or paste a piece of the page.

Showing it the page would help a lot. It is also the most dangerous addition here, because a page's text could give orders to something with a terminal. It needs [its own design](08-roadmap.md#phase-4-wider-features), and this plan doesn't include it.

## Tests that must exist

Each uses real WebKit and two local test sites, unless it says otherwise.

1. A mod for site A never runs on site B, in a frame of B inside A, or after a redirect from A to B.
2. A mod gets exactly the sites in its manifest. (No WebKit needed.)
3. A new version with a mistake leaves the old one running. (No WebKit needed.)
4. A change in the mod's folder doesn't reach the running copy until it is loaded again.
5. `cookies`, `nativeMessaging`, `externally_connectable`, `file:`, and an unknown permission in either file are each refused. (No WebKit needed.)
6. A folder with a link to a file outside it is refused. (No WebKit needed.)
7. An error message chosen by a page never appears in `config-problems`.
8. Removing a mod's folder stops it after a reload. So does **Restart Without Your Mods**.
9. A mod that asks for every site without `site:access:all` doesn't run, also when it uses a broad pattern such as `*://*.com/*`. (No WebKit needed.)
10. A mod with `site:access:all` that names one site runs only there.
11. Ads are blocked on the first page after the browser opens.
12. No script, style, block rule or redirect rule touches a site on the "never" list, also after a redirect to it.
13. A mistake in `settings.json` never makes that list shorter. (No WebKit needed.)

## Other documents that changed

- [Browser view](02-browser-view.md#security-rules): rule 1, "Mods never run inside pages", became "View and data mods never run inside pages. Site mods do, only on the sites they name." WEB-12 and WEB-15 have new levels.
- [Architecture](01-architecture.md#trust): a third kind of mod, in the trust picture and in ARC-10.
- [Interface](05-ui.md): its "page-style mod" is now a site mod.
- [Roadmap](08-roadmap.md): extensions moved forward from Phase 4.
- The [black box map](architecture.html): a nineteenth box.

## Decisions to make first

| # | Question | Suggestion |
|---|---|---|
| 1 | Is "site mod" the name? | Yes |
| 2 | Do site mods run without asking? | **Decided: yes, and without any UI.** [The pop-up](#later-a-permission-pop-up) comes later |
| 3 | Where are a site mod's permissions written? | **Decided: sites in `manifest.json`, and `site:access:all` in `mod.json` for every site.** The [full system](#permissions-in-modjson) comes later |
| 4 | Do we refuse `cookies` and programs on the Mac, although some extensions then fail? | Yes, until you miss a particular one |
| 5 | Do error messages from pages stay hidden from agents? | Yes. Agents get file, line and type of error |
| 6 | Do only site mods run code in pages, instead of [data mods too](#how-this-fits-the-hooks-plan)? | **Decided: yes** |
| 7 | When? | Step 1 can start now, since it changes nothing |
| 8 | Is this plan only for ad blocking? | **Decided: no.** A full system for making your own site mods comes first, and ad blocking runs on it |
| 9 | How do you get the blocker: offered at first start, on from the start, or added by hand? | **Decided: on from the start**, shipped with the browser. Built. Its licence must be checked before other people get the browser |
| 10 | How does it update: you click, by itself after some days, or with the browser? | **With the browser**, while it is shipped. We choose the version, and a hijacked update can't get in by itself |
| 11 | Which controls does the blocker get? | **Decided: none of its own yet** |
| 12 | What happens to the popup and settings that an extension brings, as uBlock does? | Leave them out at first. Later, perhaps a view mod's button opens them in a tab |
