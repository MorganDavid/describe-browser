# 27. Passwords without Apple's approval: plan

Written on 16 December 2026. Nothing is built yet. Two more plans go further: [passwords, properly](28-passwords-with-apples-browser-list-plan.md) and [passkeys](29-passkeys-plan.md).

**The goal: click the key in a login field, pick a login from Apple Passwords, confirm with Touch ID, and it is filled in.** No Apple developer account, no entitlement and no approval.

**It is possible.** macOS has a password panel for any app. A web page doesn't offer it by itself, but the browser can open it on the field in the page. Orion and Zigzag do this too.

**What you don't get this way:**

- **The panel doesn't know which website you are on.** It lists every login from A to Z, with a search field. Apple only tells it the website for browsers on Apple's own list. That is what plan 28 is about.
- **Nothing offers to save a new password.** You add it in the Passwords app.
- **No passkeys.** See plan 29.

In this document, **tested** means on this Mac (macOS 27.2.1) on 16 December 2026, **read** means in someone's source or report, and **inferred** is my own reasoning.

## What was tested

With a small app that was signed like ours, ad hoc and without entitlements:

| Question | Answer |
|---|---|
| Does a page offer passwords by itself? | **No.** The right-click menu of a login field has no AutoFill |
| Can the app open the panel on a username or password field in a page? | **Yes**, on both |
| Does macOS 27's own key icon show in the field? | **Yes**, and the app is told when it is clicked |
| Does the panel open after a click on the icon? | **Only if the field loses the focus and gets it back first.** Otherwise the request is accepted and nothing shows |
| Does picking a login fill the page? | **Yes, but only the field with the key.** Picked in the username field, it filled the email and not the password. The page got `beforeinput`, `input` and `change`, as if you had typed. Picking in the password field is [not tested yet](#step-0-check-that-it-fills-s) |
| Can the key be turned on when you click into a field, not before? | **Yes** |
| Does the key work again in another field, after the panel has closed? | **Yes** |
| May we start Apple's helper for Chrome's iCloud Passwords extension ourselves? | **No.** Its signature names the browsers that may start it. Others report that macOS stops it at once for any other app |

## How it works

1. A script of the browser, in a JavaScript world of its own, sets `autofillButtonType = "credentials"` on login fields. WebKit then draws the key. Only a world with `autofillScriptingEnabled` can do that, so websites can't. This is public API since macOS 27.
2. A click on it calls `_webView:didClickAutoFillButtonWithUserInfo:` on the page's UI delegate. **Private API.**
3. The browser takes the focus off the field and puts it back, waits about 0.15 s, and sends `_handleInsertFromPasswordsCommand:` to `NSApplication`. **Private API.** It is what Edit → AutoFill → Passwords… sends in every app.
4. macOS shows the panel at the field, asks for Touch ID, and types the login into the page. **The browser never asks for your passwords or handles them.** The page gets them, as in Safari.

**If Apple removes one of the two private names**, the browser must notice and leave out the key, not crash: check with `respondsToSelector:` before each launch of the feature. Nothing else depends on it. We already can't be in the Mac App Store, so private API costs nothing new.

## What it is made of

| Part | Where | Why there |
|---|---|---|
| Finding login fields, the key, the focus and the panel | **Web engine**, in a new file `src/web/password_panel.rs` | Only this box knows WebKit |
| Asking for the panel on the page on screen | **Browser**, through one new function of `WebPage`: `open_password_panel()` | It knows which page that is |
| `browser.openPasswordPanel` | **Actions** | So that a key, a menu item or a mod can open it |
| A menu item and a key | The default configs | You can change them |

**One small interface change, and nothing for mods to read.** A mod can open the panel, but never learns what was picked.

## Steps

### Step 0: check that it fills (S)

**Half done.** The username field fills. Two questions are left, for the same test app:

```sh
/private/tmp/claude-501/s/631442823240/scratchpad/autofill-probe/PasswordPanelTest.app/Contents/MacOS/panel
```

It is in a temporary folder that macOS may empty.

| Test | Question | Then |
|---|---|---|
| **A**: the key in the password field | Is the password filled, and maybe the username too? | If only the password is, each login takes two picks |
| **B**: two native fields, marked as username and password | Does one pick fill both? | If so, the fallback gives one pick for both |

**The fallback** (read in Zigzag, for macOS 26 and older): put two nearly invisible native fields over the page's field, let macOS fill those, and copy the login into the page. It is worse: the browser then holds the password for a moment, and Zigzag needed many fixes for it. Only build it if two picks for each login are too annoying.

### Step 1: a key or menu item opens the panel (S)

`browser.openPasswordPanel` opens the panel on the login field that has the focus, and otherwise on the first visible password field of the page.

**Done when** the menu item opens the panel on a real login page, and does nothing on a page without a login field.

### Step 2: the key in login fields (S)

**Decide when you click into a field, and only by its label.** No guessing from names, and no watching the page for changes:

```js
document.addEventListener("focusin", (event) => {
  const field = event.composedPath()[0];
  if (field.matches?.('input[type="password"]:not([autocomplete="new-password"]), input[autocomplete~="username"]')) {
    field.autofillButtonType = "credentials";
  }
});
```

- It also finds fields that a website adds later.
- The key shows once you are in the field, not before.
- Username fields without a label get no key. Step 1 works there.
- Only the main page at first, not frames of other websites. Some logins, such as those of banks, are in a frame and need step 1.

**Done when** the key shows on five real login pages, among them one in two steps, and not in a search field.

### Step 3: tests and docs (S)

- A step for `test-config/`, done by you, because it needs Touch ID.
- A test in real WebKit that the right fields get the key. Both can use a page and a browser that are already open.
- `docs/architecture.html`, `types/core-actions.d.ts`, `schemas/shortcuts.schema.json`, `src/mod_finder/index_for_agents.md` and the skill, for the new action.

## Risks

- **You can give a password to the wrong website.** Safari protects you from fake websites, because it only suggests logins of the site that you are on. This panel doesn't. So the browser must show the true address where you can see it when you pick. Plan 28 should solve it.
- **An update of macOS can break it.** Then the key is gone, and everything else works.
- **Below macOS 27 there is no key.** The browser runs from macOS 14, so the feature must be left out there.

## Other ways

| Way | Verdict |
|---|---|
| **Use another browser as a go-between**, as the tool `apw` does: it starts Chrome in the background, with the iCloud Passwords extension, and asks that | Knows the website, and can save. But you need Chrome, an extra process and a 6-digit code at each start, and the browser handles your passwords itself. **Second choice** if the panel fails |
| **Pretend to be a browser on Apple's list**, with its name or ID | **No.** It is made to get around a security check, and the ID is also where WebKit keeps your data |
| **Turn off macOS's protection (SIP)** | **No.** Far too much risk for this |
| **Read the iCloud Keychain directly** | Not possible without Apple's own entitlements |
| **Our own list in the Mac's local keychain**, filled from an export of Passwords | Works offline and knows the website. But it is a copy that gets old, and we would have to build a password manager |
| **Bitwarden or 1Password, as an extension or through their command-line tools** | Could work fully, also with saving. A good later plan for people who use those. It doesn't give you Apple Passwords |

## Decisions for you

| Question | Suggestion |
|---|---|
| Key for `browser.openPasswordPanel` | `cmd-shift-l`. It is free in our defaults, and 1Password and Bitwarden users know it from there |
| Should the key icon be on by default? | Yes, with a setting to turn it off |

## Sources

- Zigzag, a WebKit browser with an Apache 2.0 licence: [the panel](https://github.com/ZigaoWang/zigzag/issues/132), [why it doesn't know the website](https://github.com/ZigaoWang/zigzag/issues/138). If we copy its code rather than the idea, its licence must go into `licenses/`.
- [A measurement of what a web view offers](https://github.com/LoonSecIO/LoonInspect/issues/956), which found the same as here.
- [How Apple limits its helper](https://joshparnham.com/2026/07/accessing-sensitive-passwords-app-account-data-on-macos-cve-2025-24169/) and [Apple's list of browsers](https://github.com/apple/password-manager-resources#web-browser-extension-distribution-information).
- [`apw`](https://github.com/bendews/apw).
