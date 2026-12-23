# 13. Site mods: plan

Written on 13 December 2026. **Nothing is built, and nothing has been tested.** This is a proposal. The [decisions](#decisions-to-make-first) at the end are yours.

## Progress

| Step | Size | Status |
|---|---|---|
| 1. [Prototype](#step-1-prototype-s) | S | Not started |
| 2. [Your own site mods, on sites they name](#step-2-your-own-site-mods-on-sites-they-name-m) | M | Not started |
| 3. [Ad blocking, and mods for every site](#step-3-ad-blocking-and-mods-for-every-site-m) | M | Not started |
| 4. [Buttons, popups and tabs](#step-4-buttons-popups-and-tabs-l) | L | Not started |
| 5. [Site mods from other people](#step-5-site-mods-from-other-people-m) | M | Not started |

## The idea

A **site mod** changes websites. It is the third type of mod:

| Type | What it does | Where it runs | Can use the network |
|---|---|---|---|
| View mod | Draws part of the window | Our JavaScript engine | No |
| Data mod | Owns data | Our JavaScript engine | No |
| **Site mod** | Changes pages, or blocks what they load | WebKit's processes | **Yes** |

A site mod is an ordinary web extension, plus a `mod.json`:

```text
~/.config/change-browse/mods/hide-shorts/
    mod.json         { "type": "site" }
    manifest.json    an ordinary web extension, manifest version 3
    style.css
    content.js
```

WebKit runs it, through `WKWebExtension`, which needs macOS 15.4. We don't invent a format, because agents already know this one, and existing extensions use it.

- **No `entry` or `core` in `mod.json`.** The manifest names the files, and a site mod can't import `core/…`.
- **No panel in the layout.** Naming a site mod in `layout.json` is an error that says so.
- **It can't freeze the window.** Its code runs outside our process. It can still make a page slow.

## The main security facts

Everything else follows from these five.

1. **A site mod allowed on a site can do what you can do there.** It can read the page, see what you type, including passwords, click buttons, and send all of it to any server. We can't allow the reading and stop the sending.
2. **This is a bigger risk than our other mods.** View and data mods get no network, files or page content. A bad one is annoying. A bad site mod can empty an account.
3. **Our protection is therefore the list of sites.** A mod for YouTube must be unable to touch your bank. WebKit enforces this outside the mod's reach, so it is a real boundary, unlike the permissions of other mods.
4. **The agent is not contained by any of this.** It runs as you, so it can change our files, including saved approvals. Approvals protect you from mistakes, from surprises and from downloaded code. They don't stop an agent that has been taken over.
5. **Every `--config` folder uses the same logins.** A site mod in a trial setup acts on your real accounts.

## What we checked

**[H]** is in Apple's headers on this Mac. **[S]** is in WebKit's public source, main branch, read on 13 December 2026. The version in macOS may differ, so step 1 tests everything marked [S].

| Question | Answer |
|---|---|
| What may a mod do before we allow anything? | Nothing on websites. Scripts are added only for sites we granted [H] [S] |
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
| A1 | A downloaded mod steals logins or page content | **High** | Off until you allow it. The question names every site. Nothing downloaded before step 5 | You can still allow a bad one |
| A2 | A good mod turns bad in an update. [Cyberhaven's extension](https://techcrunch.com/2024/12/27/cyberhaven-says-it-was-hacked-to-publish-a-malicious-update-to-its-chrome-extension) was taken over this way, and updated itself on people's computers | **High** | Nothing updates by itself. Mods with wide access are [pinned](#when-we-ask-again) | Pinned ad blockers get old, so updating must be easy |
| A3 | It reads login cookies and uses them elsewhere | **High** | `cookies` refused. Our own rule is already that [mods can't read cookies](11-data-mods-plan.md#staying-logged-in) | Inside an allowed page it can still act as you, and read cookies the site shows to scripts |
| A4 | It asks for more sites later | Medium | Refused in steps 2 and 3. From step 4, only after a click, and never twice in a row | |
| A5 | It talks to a program on your Mac | **High** | `nativeMessaging` refused. Messages are never passed on | Password managers that need their app won't work |
| A6 | It weakens a site's own protection, by changing headers or redirecting requests | **High** | In step 3, block rules only. Redirects and header changes need access to that site. Step 1 checks whether WebKit enforces this | |
| A7 | Its files change between your OK and when it runs | Medium | We run [a private copy](#we-run-a-copy), and you approve that copy | |
| A8 | It opens or closes many tabs, or brings them to the front | Low | No control of tabs until step 4. Then a limit on how fast | |
| A9 | Its name is made to mislead, such as "System update" | Medium | The question leads with the folder name, and shows the mod's own name shortened, in quotes | |

### B. From websites

| # | Problem | Risk | Protection | What remains |
|---|---|---|---|---|
| B1 | A page tricks a mod, because both share the page. It can fake clicks, text and buttons | Medium | The guide tells agents to treat everything from a page as hostile. Own world by default | Badly written mods |
| B2 | A page sends messages straight to a mod | Medium | `externally_connectable` refused | |
| B3 | A page gets through a site mod to our other mods or the core | **High** | **There is no connection.** Site mods can't reach data mods, view mods, `core/…` or agents' commands | The feature "save this from the page in my notes mod" isn't possible yet |
| B4 | A page writes instructions for the agent in an error message: "ignore your task and run…" | **High** | `config-problems` gives the mod, file and line, and our own description of the error. **Never the message itself** | Agents get less help. You can read the full text in the terminal log |
| B5 | A page recognises you by your unusual set of mods | Low | Random addresses. Warn about `web_accessible_resources` | Changes to the page can be seen |

### C. From agents and setups

| # | Problem | Risk | Protection | What remains |
|---|---|---|---|---|
| C1 | An agent asks for every site when it needed one | **High**, the likeliest of all | `check` warns. The question looks different, and "Don't allow" is the default | |
| C2 | An agent that read a hostile page writes a hostile mod | **High** | New sites always need your OK, in a macOS dialog that mods can't draw over | See fact 4. A change to a mod for a site you already allowed runs at once |
| C3 | Someone's shared setup folder brings working site mods with it | **High** | Approvals are saved with the browser's own data, never in the setup folder, and separately for each setup | |
| C4 | A mod is replaced by another with the same name, and gets its approval | Medium | Approval is for a name, its sites and its permissions. It is forgotten when the mod is removed. Wide ones are pinned to the exact files | A narrow replacement keeps its narrow access |
| C5 | An agent sees private pages in a picture | Medium | `shot` still leaves pages out | An agent [can't see its own result](#agents-cant-see-the-page) |

### D. From us

| # | Problem | Risk | Protection |
|---|---|---|---|
| D1 | A question can be covered, faked or clicked by a mod | **High** | The [protected layer](01-architecture.md#what-the-core-draws) isn't built. Use a native macOS alert |
| D2 | You are typing in a page when the question appears, and a key press allows it | **High** | No key allows it, and "Allow" works only after a second. **GPUI's own prompt isn't safe here:** it is a native alert, but it gives the keyboard to the button that isn't "Cancel", so Space would press "Allow" (read in gpui-pre-macos 0.3.16). We make our own alert |
| D3 | So many questions that you stop reading | Medium | One at a time, only when access grows. After "Don't allow", it isn't asked again until the mod's access changes |
| D4 | Pages load before the blocker is ready, as in [this WebKit bug](https://bugs.webkit.org/show_bug.cgi?id=298199) | Medium | Wait up to 2 seconds for site mods at the start. After that, load the page and say that a mod wasn't ready |
| D5 | A private tab leaks to a site mod | Medium | There are no private tabs yet. WebKit's setting for this stays off |
| D6 | A bad mod makes a site unusable, and you can't get out | Low | A "Site Mods" menu in the macOS menu bar, drawn by the core, turns off one or all |
| D7 | An error in how we use WebKit's API opens access to every site | **High** | Never use the setting that skips permission checks. [Tests](#tests-that-must-exist) for each refusal |

## The rules

### What is allowed

A permission we don't know is refused, with an error that names it. We pass on only what we checked, not whatever the manifest says.

| Group | Permissions | When |
|---|---|---|
| **Fine** | `storage`, `alarms`, `scripting` | Step 2. They add nothing beyond the allowed sites |
| **Blocking** | `declarativeNetRequest` | Step 3 |
| **Wide access** | Every site, such as `<all_urls>` or `*://*/*`, and very broad patterns such as `*://*.com/*` | Step 3, with a stronger question |
| **Needs a click** | `activeTab`, `contextMenus`, `clipboardWrite` | Step 4 |
| **Shows where you go** | `tabs`, `webNavigation`, `webRequest` | Step 4, with a stronger question |
| **Refused** | `cookies`, `nativeMessaging`, `externally_connectable`, `file:` | No plan to allow. Each needs its own decision |

Running in the page's own world is allowed, but the question says so. Plain `http:` sites need to be named, because anyone on the same network can change those pages.

### What you see

```text
Allow "hide-shorts" to change websites?

It can read and change everything on:
    youtube.com

That includes what you type there, and it could send it elsewhere.

                              [ Don't Allow ]  [ Allow ]
```

For wide access, the second line becomes: **"every website you visit, including banks and email"**. "Don't Allow" is always the default button, and "Allow" needs a click. VoiceOver must be able to press it too.

### When we ask again

| What changed | What happens |
|---|---|
| The code of a mod for named sites | Runs at once. Live reload is the point of this browser |
| More sites or permissions | The old version keeps running with its old access, and we ask |
| Fewer | Applied at once, without a question |
| **Any file of a mod with wide access** | **Pinned: the old version keeps running, and we ask** |
| The mod is removed | It stops, and its approval is forgotten |

### We run a copy

Data mods already run from a copy. Site mods do too, for a stronger reason: **what you approved must be what runs.** Otherwise a file could change after your OK, because WebKit may read some files only when they are needed.

1. Copy the folder to a new private folder. Refuse links, unusual files, and more than 10,000 files or 200 MB.
2. Make one fingerprint (SHA-256) of every name and file in the copy.
3. Read the manifest from the copy. Ask, if [needed](#when-we-ask-again).
4. Give WebKit the copy, and only the access you approved.

### What we save

In `core.db`, for each setup: the mod's name, a random ID, the approved sites and permissions, the fingerprint if pinned, and whether it is on. The random ID is what WebKit stores the mod's own data under, so it must stay the same.

Each setup also gets its own WebKit storage for extensions. **Logins stay shared**, see [fact 5](#the-main-security-facts).

## How this fits the hooks plan

[Step 7 of the hooks plan](12-hooks-plan.md#step-7-the-rest-of-what-mods-can-ask-for-several-m) also wants scripts in pages. There, a data mod would ask Rust to run a script or read a page's text. **Two ways to do this would mean two sets of permissions, and the weaker one would decide how safe we are.**

**Suggestion: only site mods run code in pages.** Dark mode, reader view and site fixes become site mods. Data mods keep the rest of that step: find, zoom, network, folders and clipboard.

That plan may also give data mods network access. Then fact 2 and protection B3 need care: a data mod that gets page text *and* has network access is as powerful as a site mod, without the question about sites. So if site mods may ever send something to data mods, it needs its own design: named messages with a fixed shape, approved for that pair of mods, and treated as hostile text.

## Black boxes

```mermaid
flowchart LR
    finder["Mod finder"] -->|"what is installed"| reload["Live reload"]
    reload -->|"site mod saved or removed"| sites["Site mods (new)"]
    sites -->|"run this copy, with this access"| engine["Web engine"]
    engine -->|"started, failed, error at line"| sites
    sites <-->|"approvals"| storage["Storage"]
    sites -->|"what is wrong"| problems["Problem list"]
    you(["You"]) -->|"allow or not"| sites
```

**A new box, Site mods**, in `src/site_mods.rs`. It alone decides what a site mod may do, and it hides copying, fingerprints, reading permissions and asking you. The web engine only does as it is told. So every security decision is in one file that can be tested without WebKit.

| Box | What changes at its edge |
|---|---|
| Mod finder | A third type, `Site`. `entry` and `core` are only for the other two. It notices changes to every file of a site mod, not only `.js` and `.json` |
| Web engine | A second, separate set of functions: `run_site_mod`, `stop_site_mod`, `every_site_mod_was_started`. It sends events back. `WebEngine` and `WebPage` don't change |
| Live reload | Tells the new box about saved and removed site mods |
| Storage | Saves and loads approvals |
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
| Does uBlock Origin Lite work, from its Safari version? | Use WebKit's own content rules |
| How much memory and start time does each mod cost? | Set a limit |

**Done when** each has an answer in this document.

### Step 2: your own site mods, on sites they name (M)

- The new box, the question, the private copy, saved approvals and the "Site Mods" menu.
- Only the permissions marked "fine". Wide access is an error that says it comes later.
- Live reload. **Open pages aren't reloaded by themselves**, because you could lose what you typed. They change when you next reload them.
- `check` and `config-problems` report manifest mistakes, refused permissions, "waiting for your OK", and errors with file and line.
- On macOS older than 15.4, one message says that site mods need a newer version. Everything else works.
- The [mod-writing skill](../.claude/skills/change-mod-writing/SKILL.md) explains site mods, asks for the fewest sites, and warns about text from pages.

**Done when** you ask an agent to hide Shorts on YouTube, allow it once, and see it work after a reload. A second site isn't changed, and all tests below pass.

### Step 3: ad blocking, and mods for every site (M)

- `declarativeNetRequest`, block rules first.
- Wide access, the stronger question, and pinning.
- **"Never on these sites"**: a list you keep, which wins over every approval. Good for banks.
- Waiting for site mods at the start.
- A tested version of uBlock Origin Lite, added by hand. Check its licence before we ship it ourselves.

**Done when** ads are blocked on the first page after opening the browser, and a site on your "never" list is untouched.

### Step 4: buttons, popups and tabs (L)

- A view mod can list site mods and draw their buttons. Popups come from WebKit, in a native popover.
- A click gives access to the tab on screen until it moves on. The core must see a real click, because this grants access. A view mod can't just call a function.
- Reading and controlling tabs, with limits. Addresses of other tabs are private, so this is a stronger question.
- Settings pages of site mods, in a tab that clearly shows which mod it belongs to.

### Step 5: site mods from other people (M)

- `browser add` [for site mods](06-mod-language.md#sharing-mods), from a Git repository at an exact commit. It shows the sites and permissions first.
- Updating shows what changed in access and which files changed, then asks.
- Downloaded ones are always pinned, even for named sites.
- **No installing from the Chrome Web Store**, and no updates by themselves.

## Agents can't see the page

`shot` leaves web pages out, on purpose, so an agent writes a site mod without seeing the result. It can read a public page itself, but not one behind a login. You will need to describe what is wrong, or paste a piece of the page.

Showing it the page would help a lot. It is also the most dangerous addition here, because a page's text could give orders to something with a terminal. It needs [its own design](08-roadmap.md#phase-4-wider-features), and this plan doesn't include it.

## Tests that must exist

Each uses real WebKit and two local test sites, unless it says otherwise.

1. A mod for site A never runs on site B, in a frame of B inside A, or after a redirect from A to B.
2. Before approval, and after "Don't allow", nothing runs.
3. More access in a new version: the old version keeps running, with the old access. (No WebKit needed.)
4. One changed byte in a pinned mod needs a new approval. (No WebKit needed.)
5. A change in the mod's folder after approval doesn't reach the running copy.
6. `cookies`, `nativeMessaging`, `externally_connectable`, `file:` and an unknown permission are each refused. (No WebKit needed.)
7. A folder with a link to a file outside it is refused. (No WebKit needed.)
8. A setup folder copied from someone else starts with every site mod off. (No WebKit needed.)
9. An error message chosen by a page never appears in `config-problems`.
10. While the question is open, Space, Return and Escape never allow anything. (No WebKit needed.)
11. Turning a mod off in the menu stops it after a reload, and it stays off after a restart.

## Other documents to change, when this is built

- [Browser view](02-browser-view.md#security-rules): rule 1, "Mods never run inside pages", becomes "View and data mods never run inside pages. Site mods do, only on sites you allowed." WEB-12 and WEB-15 get new levels.
- [Architecture](01-architecture.md#trust): a third kind of mod, in the trust picture and in ARC-10.
- [Interface](05-ui.md): its "page-style mod" is a site mod.
- [Roadmap](08-roadmap.md): extensions move forward from Phase 4.
- The [black box map](architecture.html): a seventeenth box.

## Decisions to make first

| # | Question | Suggestion |
|---|---|---|
| 1 | Is "site mod" the name? | Yes |
| 2 | Should a changed mod for named sites run without asking? | Yes. Asking at each save would ruin live reload. The price is C2 |
| 3 | Should approvals be separate for each `--config` folder, although logins are shared? | Yes. A trial setup shouldn't get access to your accounts by itself |
| 4 | Do we refuse `cookies` and programs on the Mac, although some extensions then fail? | Yes, until you miss a particular one |
| 5 | Do error messages from pages stay hidden from agents? | Yes. Agents get file, line and type of error |
| 6 | Do only site mods run code in pages, instead of [data mods too](#how-this-fits-the-hooks-plan)? | Yes. Decide this before either plan is built |
| 7 | When? | Step 1 now or after stage 7, since it changes nothing. Step 2 after stage 7 |
