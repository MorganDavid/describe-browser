# 28. Passwords, properly: plan

Written on 16 December 2026. Nothing is built yet. It builds on [passwords without Apple's approval](27-passwords-without-apples-approval-plan.md), and shares its first steps with [passkeys](29-passkeys-plan.md).

**The goal: click a login field and see your logins from Apple Passwords for this website, and only those. After you sign up somewhere, the browser offers to save the new login.**

**It is possible, but not soon, and not with the panel of plan 27 alone.**

- **The way that does all of it is Apple's own iCloud Passwords extension**, the one for Chrome. It suggests, fills, saves and gives one-time codes. Our browser must learn to run it. That is the large part of this plan.
- **Apple's helper must accept our browser.** It accepts browsers on Apple's list, **or** any app with the passkey entitlement of plan 29. The entitlement needs no macOS update. The list does.
- **The panel only goes by the list.** The entitlement doesn't give it suggestions.
- **We can't get onto the list in a useful way yet.** It is a list of browsers that can install extensions from a store, and ours can't. The same extension work would change that.

**So the order is: the entitlement first, then the extension, then the list.** Plan 27's panel is what you use until then.

In this document, **tested** means on this Mac (macOS 27.2.1) on 16 December 2026, **read** means in Apple's pages, someone's source or a report, and **inferred** is my own reasoning. "Read in macOS" means that I looked at the code of macOS without running it.

## What makes the panel show "Suggested"

Zigzag's explanation is right. This is what Apple's code does (read in macOS):

1. It takes the **bundle ID** of the app and looks it up in a file inside macOS, `ExtensionDistributionInformation.json`.
2. **Not in the file: it stops here**, and you get every login from A to Z.
3. In the file: it runs this AppleScript, with the path of the app. If that gives nothing, it tries again with `active tab`, as Chrome calls it.

   ```applescript
   if application "/Applications/….app" is running
     tell application "/Applications/….app"
       return URL of current tab of first window
     end tell
   end if
   ```

4. It uses that address to choose the suggestions.

| Question | Answer | How I know |
|---|---|---|
| Who may be asked for the address? | Only the apps that the helper's own signature names, again by **bundle ID** | Tested: its signature names them one by one |
| Is the team or signature checked for the panel? | **I found no such check.** The file in macOS has no team IDs | Tested for the file, read in macOS for the code |
| Does the **passkey entitlement** help? | **No.** The code only asks for the bundle ID. Zigzag had the entitlement from 29 October 2026, and still got no suggestions on 11 November | Read in macOS, and in Zigzag's history and issue |
| Does macOS ask you for permission? | **No.** The helper has a standing permission for this | Tested: it is in its signature |
| What must our app answer? | Only that one question. A short dictionary (`.sdef`) with `window`, `current tab` and `URL`, and `NSAppleScriptEnabled` and `OSAScriptingDefinition` in `Info.plist` | Tested: a small ad hoc signed app answered exactly this script, sent by itself |

Not tested: suggestions in the real panel. That needs a browser on the list, and your logins on the screen.

## Why the list alone doesn't help us yet

Apple keeps [a public list](https://github.com/apple/password-manager-resources#web-browser-extension-distribution-information), and copies it into macOS. Anyone can send a change. Most small browsers are accepted.

**The list is about extensions.** Each entry says from which stores the browser can install them. The form asks you to confirm that it really can.

| | |
|---|---|
| **May we be on it without a store?** | **Yes.** [Aether](https://github.com/apple/password-manager-resources/pull/1877), a WebKit browser like ours, was accepted on 8 December 2026 with an empty list of stores |
| **Would that give us suggestions?** | **Probably not** (inferred). DuckDuckGo has had an empty list since May 2025. On this Mac it is missing from the file that the panel looks in, and from the helper for the extension. It is only in the list of apps that may be asked for their address (all tested) |
| **May we write "Chrome Web Store" now?** | **No, that would be untrue.** Our [site mods](13-site-mods-plan.md) use the same kind of extension, but you can't install one from a store |

We also miss another of Apple's rules today: `Info.plist` must name `http` and `https`. [Step 2 of plan 29](29-passkeys-plan.md#step-2-be-a-browser-that-apple-can-try-m) does that.

### How long the list takes

**Until Apple accepts it:** from the same day to about 6 weeks. Some wait longer: the oldest open request I saw is from May 2026.

**After that, macOS needs an update.** Plan for 2 to 5 months:

| Browser | Accepted | In macOS |
|---|---|---|
| [Zen](https://github.com/apple/password-manager-resources/issues/895), corrected | 5 May 2025 | Works in 15.6, a user wrote on 11 August 2025: at most 14 weeks |
| [Comet](https://github.com/apple/password-manager-resources/pull/951) | 25 July 2025 | 26.1, on 3 November 2025, going by an Apple employee's answer: **about 14 weeks** |
| [Bowser](https://github.com/apple/password-manager-resources/pull/1137) | 4 July 2026 | Is in 27.2.1 of 9 November 2026 (tested): at most 18 weeks |
| Linen, LibreWolf and everyone after them | From 4 September 2026 | **Not in 27.2.1** (tested): already more than 9 weeks |

macOS 27.3 came out on 14 December. This Mac doesn't have it, so I don't know whom it added.

## The panel or the extension

| | Panel of plan 27, today | Panel, when on the list | iCloud Passwords extension |
|---|---|---|---|
| Logins of this website on a click | No, all of them | **Yes** | **Yes** |
| By itself when you enter the field | No | No. We could open the panel, but not a small list (inferred) | **Yes**, in a list under the field |
| Protects you from a fake website | No | **Yes**, if you only use suggestions | **Yes** |
| Saves new and changed passwords | No | No | **Yes** |
| Makes a strong password | No | No | No. It sends you to the Passwords app |
| One-time codes | Not tested | Not tested. Its code has them | **Yes**, those kept in Passwords |
| 1Password and others | They appear if turned on in macOS (read, Zigzag) | The same | Their own extension, which comes later |
| Extra effort for you | Touch ID | Touch ID | **A 6-digit code after each start of the browser**, and Touch ID for each login (read, reports) |
| Needs from Apple | Nothing | The list, and a macOS update | The entitlement **or** the list |
| Work for us | S to M | S more | **L** |

The column for the extension is read, from the extension's own code and its [store page](https://chromewebstore.google.com/detail/icloud-passwords/pejdijmoenmkgeppbflobdenhhabjlaj).

**I recommend the extension as the goal.** It is the only way with saving, and Apple's official one for other browsers. Keep the panel beside it: it works without a code and without approval.

**Does it work in a browser like ours?** Zigzag also uses WebKit, isn't on the list, and has the entitlement. Its users [report](https://github.com/ZigaoWang/zigzag/issues/248) that Apple's extension works. But it took many fixes.

## Official functions of macOS

I read the headers of macOS 27.2. **None of them gives a browser the passwords of any website.**

| Function | For any website? |
|---|---|
| `ASAuthorizationPasswordProvider` | **No.** Only for domains that name our app in a file on their server |
| `SecAddSharedWebCredential` | **No**, the same rule. Deprecated |
| `ASCredentialDataManager` | Its `save(password:)` would be what we want, but it is marked **unavailable on macOS** |
| `ASSavePasswordRequest`, `ASGeneratePasswordsRequest` | Only iOS and visionOS, and for makers of password managers |
| Password provider extensions (`ASCredentialProviderViewController`) | For password managers, so the other way round |
| `ASDeliveredVerificationCodesManager`, new in macOS 27 | **Maybe.** Gives codes from messages and mail, with their website. Nothing in the header ties it to our own domains. I haven't tried it. Worth a small test later |
| `ASWebAuthenticationSession` | For logging in to an app's own service |

Passkeys are different: browsers get an official function for any website, with the entitlement that also opens Apple's helper, so see [plan 29](29-passkeys-plan.md).

## What it takes

[Plan 29](29-passkeys-plan.md#what-it-takes) has the account, the signing and the public download. **Do those once, for both plans.** Only the rest is here.

| From you | From us |
|---|---|
| The entitlement request of plan 29 | Running Apple's extension |
| Adding Apple's extension, with one click | Getting it from the Chrome Web Store |
| The 6-digit code and Touch ID | Opening the box for that code |
| Testing with your own logins. **An agent can't and shouldn't** | A test page, and fake logins for our own tests |
| Sending the request for the list, in your name | Its text, after checking our own signature |

**A personal account is enough for the list** (read): Sintra was [accepted on 14 December 2026](https://github.com/apple/password-manager-resources/pull/1968), signed in a person's name. For the entitlement it is [not certain](29-passkeys-plan.md#company-or-personal-account).

**Entitlement or list first?** The entitlement, as plan 29 says:

- It works as soon as Apple gives it. On macOS 27 the helper then starts for us (tested that its signature allows this, not that it happens).
- The list would give us little until we can install from a store.
- **But the entitlement alone shows you nothing.** You only get suggestions once the extension runs.

**On macOS 26 and older, only the list counts** (read, [Josh Parnham](https://joshparnham.com/2026/07/accessing-sensitive-passwords-app-account-data-on-macos-cve-2025-24169/)).

## Steps

Plan 27 first. Then steps 1 to 3 of plan 29. While Apple decides, we can do steps 1 and 2 here.

### Step 1: does the extension run at all? (M)

A test app outside the browser, with WebKit and Apple's extension. **Do this before any larger work.**

Others found these problems, all read:

- WebKit doesn't have every function that it uses. [In one browser](https://github.com/apple/password-manager-resources/issues/1941) it stopped at `webNavigation.onHistoryStateUpdated`. We must add the missing ones to our copy.
- WebKit stops its background after two quiet minutes, and then [you need a new code](https://github.com/ZigaoWang/zigzag/issues/98).
- Its request to open the box for the code must work.

**Done when** it shows its box for the code, and asks to start Apple's helper. Without the entitlement macOS stops the helper there, and that is fine.

### Step 2: site mods that can do what this one needs (L)

- **A button in the address bar** that opens an extension's own small page.
- The permissions `webNavigation` and `contextMenus`, which [site mods](13-site-mods-plan.md#what-is-allowed) plan for their step 4, and `privacy` and `declarativeContent`, which are new.
- **Talking to a program on your Mac: only this extension, with only Apple's helper.** Both are fixed in the code. `nativeMessaging` stays refused for every other mod.

**Done when** the extension runs in the browser, and another mod that asks for the helper is refused.

### Step 3: fill and save (M, needs the entitlement)

Connect it to Apple's helper, and fix what doesn't work.

**Done when** you can do all of this on five real websites: see your logins on entering the field, fill one, sign up and save, change a password, and use a one-time code. And it still works after ten quiet minutes.

### Step 4: install it from the Chrome Web Store (M)

A button that downloads the extension from Apple's page in the store, checks its signature, and adds it. We don't ship Apple's extension ourselves.

**For the list, it must work for other extensions too.** They get the same rules as every site mod, so many won't run. Say that openly in the request.

**Done when** you add iCloud Passwords and one other extension without the terminal.

### Step 5: the list, and suggestions in the panel (S, then months)

1. **Answer the AppleScript question above.** Nothing else: no scripts in pages, no other tabs. `first window` must be the browser's window, not a menu or the small window of a dialog.
2. You send the request, with the website, the download and the output of `codesign -d -vvvv`.

**Done when** the request is accepted. After a macOS update, this shows whether we are in:

```sh
grep -c com.describebrowser.browser /System/Volumes/Preboot/Cryptexes/OS/System/Library/PrivateFrameworks/SafariCore.framework/Versions/A/Resources/ExtensionDistributionInformation.json
```

Then the panel must show "Suggested" on a real login page.

### Step 6: 1Password and others (M each, optional)

[1Password accepts other browsers](https://support.1password.com/additional-browsers/) if they are signed and can install its extension (read). Each one needs its own exception for its own program, and you decide about each.

### Tests and docs (S, with each step)

- In real WebKit, with a small extension and a fake helper of ours: messages go both ways, and every other pair is refused. One page in a browser that is already open.
- A test that the AppleScript answer is the address of the tab on screen.
- A step for `test-config/`, done by you.
- The map, plan 13, `src/mod_finder/index_for_agents.md`, the skill, `types/` and `schemas/` for what changes for mods.

## Which boxes change

| Box | Change | What crosses |
|---|---|---|
| **Site mods** | Decides which extension may talk to which program | One more fact in `run_site_mod(mod)`, to the web engine: that program |
| **Web engine** | Runs the extension, adds what WebKit lacks, starts the helper and passes messages on. It never looks into them | New: an extension has a button, or wants its small page opened |
| **Browser** | Passes on clicks on that button | New: the buttons, and a click on one |
| **Core API** | The address bar, a mod, draws the button | A list of buttons, and a function to press one. **Mods never see a login** |
| **A new small box for AppleScript** | Answers one question | Only reads the address of the shown tab, from the browser |
| `Info.plist` and `macos/` | The dictionary | No box |

This is more than one change between boxes, so review step 2 with care before building it.

## Risks

- **Step 2 is large, and for one extension.** It also gives us buttons and small pages for other extensions, which are planned anyway.
- **Apple changes the extension.** It updates often, ours would be a changed copy, and a new version can break it. Ours must not update without a test.
- **The browser runs code that can read every page.** Apple's extension is trustworthy, but the exception must be for exactly its ID. Otherwise another mod could ask for your logins.
- **Apple says no to the entitlement.** Then do step 4 and the list, and wait for a macOS update. The steps stay the same, only step 3 comes later.
- **The code at each start is annoying.** It is Apple's design. Plan 27's panel doesn't have it.
- **Other apps can ask for your current address** after step 5. macOS asks you first for each of them, except for Apple's helper.
- **macOS can change the file, the script or the rule at any time.** None of it is documented, except the list.

## Other ways

| Way | Verdict |
|---|---|
| **Talk to Apple's helper ourselves**, without the extension, as [`apw`](https://github.com/bendews/apw) does | Nicer: our own list in our own look, and no gaps in WebKit. But Apple doesn't document it, the browser then handles passwords itself, and we would have to find login fields and do the encryption. **Second choice, if step 1 fails** |
| **The list with no stores, now** | Accepted for others, but probably no suggestions. Not worth your time |
| **Only the panel, and wait for the list** | Not possible without extensions from a store, see above |
| **Use the ID of a browser on the list** | **No**, as in plan 27 |

## Decisions for you

| Question | Suggestion |
|---|---|
| Is saving and real suggestions worth a large project? | **Only if this becomes your daily browser.** Otherwise stop after plan 27 |
| Entitlement or list first? | The entitlement |
| May one extension talk to one program on your Mac? | Yes, Apple's with Apple's, and nothing else |
| May the browser install extensions from the Chrome Web Store? | Decide after step 3. Without it, no list and no "Suggested" in the panel. It also needs the [pop-up that asks you](13-site-mods-plan.md#later-a-permission-pop-up) first |
| Should other apps be able to ask for the current address? | Yes, only that |

## Not known

- Whether "Suggested" appears for **our** app once it is on the list. All of it is read in macOS, not seen.
- Whether a browser without a store gets suggestions. DuckDuckGo suggests no. Aether will show it, after a macOS update.
- What macOS 27.3 changed.
- Whether Apple's helper does its work for us after it starts.
- How much of the extension is missing in WebKit. Step 1 finds out.

## Sources

- Tested on this Mac: the list in macOS against Apple's public one, the signatures of `PasswordManagerBrowserExtensionHelper` and `SafariPlatformSupport.Helper`, the signature of Zigzag 1.0.0, and the AppleScript. No login or panel was opened.
- Apple: [the list and its rules](https://github.com/apple/password-manager-resources#web-browser-extension-distribution-information), [what the form asks](https://github.com/apple/password-manager-resources/blob/main/.github/PULL_REQUEST_TEMPLATE.md), [LibreWolf still missing in 27.2.1](https://github.com/apple/password-manager-resources/issues/1938), [macOS release dates](https://support.apple.com/en-us/100100), [the entitlement](https://developer.apple.com/documentation/bundleresources/entitlements/com.apple.developer.web-browser.public-key-credential).
- Zigzag: [no suggestions](https://github.com/ZigaoWang/zigzag/issues/138), [Apple's extension in it](https://github.com/ZigaoWang/zigzag/issues/248), [codes asked again](https://github.com/ZigaoWang/zigzag/issues/98).
- [ego lite](https://github.com/citrolabs/ego-lite/issues/362): iCloud Passwords worked after Apple's approval.
- Codes after each start: [Zen and Firefox users](https://github.com/apple/password-manager-resources/issues/895).
