# 29. Passkeys: plan

Written on 16 December 2026. Nothing is built yet. This is the third of three plans: [passwords without Apple's approval](27-passwords-without-apples-approval-plan.md), [passwords, properly](28-passwords-with-apples-browser-list-plan.md), and this one.

**The goal: press "Sign in with a passkey" on any website, confirm with Touch ID, and you are in.** With the passkeys that you already have in Apple Passwords, and new ones are saved there too.

**It needs Apple's permission, and then little code.**

- **Apple must give our app one entitlement**, a permission that is part of its signature. It is free, but needs a developer account for 99 USD a year, a download that Apple can try, and patience: dated reports go from about 3 weeks to more than 6.
- **After that, WebKit does nearly everything**: Apple's own sheet, Touch ID, security keys, and a phone by QR code.
- **Without it, nothing works in our pages**, not even a USB security key. There is no good way around it for passkeys in Apple Passwords.
- **The same entitlement also unlocks Apple's password helper**, which plan 28 needs. So one request may serve both plans.

**The main open question: must it be a company's account?** Apple's page says yes. But two browsers that have the entitlement are signed in a person's name. See [below](#company-or-personal-account).

In this document, **tested** means on this Mac (macOS 27.2.1) on 16 December 2026, **read** means in Apple's pages, someone's source or a report, and **inferred** is my own reasoning.

## What was tested

With a small app that was signed like ours, ad hoc and without entitlements. Every request was for `example.com`, where there are no passkeys, and nothing was confirmed.

| Question | Answer |
|---|---|
| Does a page see that passkeys exist? | **Yes**, `PublicKeyCredential` is there |
| Is Touch ID offered (`isUserVerifyingPlatformAuthenticatorAvailable`)? | **No** |
| Are passkeys in the login field offered (`isConditionalMediationAvailable`)? | **No** |
| What does the newer question `getClientCapabilities` say? | **Yes to everything**, which is wrong. Websites that ask this way offer a passkey that can't work |
| What happens on `navigator.credentials.get`? | `NotAllowedError` after 1 to 4 ms, and no window |
| The same for only a USB key, or only a phone? | **The same error** |
| And for creating a passkey, on this Mac or on a USB key? | **The same error** |
| What does macOS's log say? | `Client is missing web browser entitlement` |
| May an app like ours look for USB security keys by itself? | **Yes**, without a question. No key was plugged in, so nothing was read from one |
| Who may start Apple's password helper? | Its signature names some browsers, **or any app with this passkey entitlement** |

I also looked at the signatures of two released browsers, without running them: [Zigzag](https://github.com/ZigaoWang/zigzag) and [Search](https://github.com/driceroland/Search). Both use WebKit, have the entitlement, and are distributed outside the App Store.

## What Apple asks for

The entitlement is `com.apple.developer.web-browser.public-key-credential`. From [Apple's page](https://developer.apple.com/documentation/bundleresources/entitlements/com.apple.developer.web-browser.public-key-credential) (read):

| Apple's rule | Do we meet it? |
|---|---|
| The app can be somebody's web browser | Yes |
| `Info.plist` names `http` and `https` | **No.** It also means that we must open links from other apps |
| At the start there is an address field, a search or bookmarks | Yes, in our defaults. Check it with an empty setup |
| An address opens exactly that page | Yes |
| The **Account Holder of an organisation's account** asks, through [the form](https://developer.apple.com/contact/request/macos-browsers-passkeys/) | **No account yet** |

The form is behind a login, so I haven't seen it. A developer who has [says](https://github.com/ziadmyassine/luna-browser/issues/90) that it wants a registered bundle ID and **a link where Apple can download the browser**. Another was [refused at first](https://github.com/aamancio/talos-browser/issues/14), because Apple had no clear way to try the app without an account.

**Our repository is private and has no downloads.** So before we can ask, there must be a signed and notarised download on a public page. The source can stay private.

### Company or personal account

| Evidence | Says |
|---|---|
| Apple's page, and [Apple's support in June 2026](https://developer.apple.com/forums/thread/829169) | Organisation only |
| Zigzag's and Search's signatures (tested) | The team has **a person's name**. A company's account shows the company's name, so these look like personal accounts (inferred) |
| [Akari](https://developer.apple.com/forums/thread/852550), a personal account | Apple wrote that the entitlement was issued, but it never appeared in the account. I couldn't read the only answer |

So our old note, "a personal account appears insufficient", is right on paper and probably wrong in practice. **Nobody can promise that it works.** An organisation needs [a legal entity, a D-U-N-S number and a website](https://developer.apple.com/programs/enroll/). A trade name isn't enough.

### How long it takes

Apple gives no time. These are dated reports:

| Browser | Asked | Result |
|---|---|---|
| Search | not known | Granted 22 September 2026, says its history. Two days after its repository was created |
| Zigzag | not known | Granted by 29 October 2026, four days after its repository was created |
| [Akari](https://developer.apple.com/forums/thread/852550) | 23 September 2026 | "Issued" 12 October, but not usable on 18 October |
| [Cra](https://developer.apple.com/forums/thread/856866) | 27 October 2026 | Granted 8 December: **6 weeks**, a few hours after support passed it on |
| [Ardia](https://github.com/ardia-browser/ardia/issues/3247) | before 25 October 2026 | Granted by 21 November |
| [cmds](https://github.com/nntokyo/cmds/issues/162) | 8 November 2026 | **Still waiting** on 15 December |
| [Candoa](https://github.com/aamancio/talos-browser/issues/14) | again on 30 July 2026, after a refusal | Still waiting on 8 August. Nothing newer found |

**Plan for 3 to 8 weeks, and for a no.** After about 4 weeks, write to Apple under Contact Us → Development and Technical → Entitlements, with a picture of the request. That is what helped Cra.

## How it works with the entitlement

**WebKit calls Apple's system by itself** (read in Apple's [guide for browsers](https://developer.apple.com/documentation/authenticationservices/passkey-use-in-web-browsers) and in WebKit's source). We don't need to write our own requests with `ASAuthorizationController`. Those are for browsers with another engine.

| Part | Who does it |
|---|---|
| Sign in, after you press the website's button | WebKit and Apple's sheet |
| Create a passkey | WebKit and Apple's sheet |
| USB security key | WebKit and Apple's sheet |
| A phone, by QR code | WebKit and Apple's sheet |
| Passkeys of 1Password and others | The same sheet, if that app is turned on in System Settings → General → AutoFill & Passwords |
| **Passkeys suggested in the login field** | **Us.** WebKit waits for a choice but draws no list. We must ask `ASAuthorizationWebBrowserPublicKeyCredentialManager` for permission and for the names, and draw it |
| Being told by macOS that you allow it | Once, in a question of macOS. Only needed for the list in the field, as Zigzag does it |

**There is one nasty bug to avoid.** When a website waits for a passkey in its login field, WebKit leaves a request open at macOS. If the page reloads or the browser quits, macOS can keep that request and then refuses **every passkey on every website** in our browser, until its helper or the Mac restarts. [Zigzag](https://github.com/ZigaoWang/zigzag/issues/348), [Ardia](https://github.com/ardia-browser/ardia/issues/7026) (on macOS 27.2.1) and Search all hit it.

**My way around it:** at first, tell websites that suggestions in the field don't exist, and never pass such a request to WebKit. The button "Sign in with a passkey" doesn't need them. Zigzag and Search instead manage these requests with much more code.

## What works without approval

| Way | Verdict |
|---|---|
| **Use the password instead**, and hide passkeys from websites so that they go straight to it | **Do this now.** Zigzag did the same before its approval. Today websites offer a passkey that fails |
| **Open this login in Safari**, with a menu item | Fine for using that website in Safari. **You won't be logged in here**: each browser has its own cookies, and macOS protects Safari's. `ASWebAuthenticationSession` gives an app only an address back, no cookies |
| **Copy the cookies from Safari** | **No.** It needs access to your whole disk, and many websites tie a session to its browser |
| **A USB security key with our own code**, with Mozilla's [authenticator-rs](https://github.com/mozilla/authenticator-rs) | **Possible** (inferred from the test above and from Firefox, which uses it), also without approval. But we would build the PIN and touch dialogs, and stand between the page and the key, where a mistake lets one website sign in as another. WebKit does it for free after approval. Only if Apple says no, and you own a key |
| **A phone by QR code with our own code** | Possible: it needs Bluetooth, which macOS asks you about, but no entitlement outside Apple's sandbox. The [Rust library](https://github.com/kanidm/webauthn-rs/tree/master/webauthn-authenticator-rs) says itself that it is **incomplete and not reviewed for security**. **Not worth it** |
| **Bitwarden or 1Password as an extension** | **Works in Zigzag and Search**, for passkeys kept *there*, not for those in Apple Passwords. Our [site mods](13-site-mods-plan.md) have no popup to log in, and refuse `nativeMessaging`. Search also had to fix a WebKit problem for 1Password. A large project of its own |
| **WebKit's private `_WKWebAuthenticationPanel`** | It exists here, and may reach USB keys. Not tested. It would be a lot of trust in private code for a small gain |
| **Write the entitlement into our own signature** | **Doesn't work.** Others report that macOS stops such an app at the start, because [Apple must have signed a profile for it](https://developer.apple.com/documentation/technotes/tn3125-inside-code-signing-provisioning-profiles) |
| **Pretend to be another browser, or turn off SIP** | **No.** Both get around a security check |

## What it takes

| From you | From us |
|---|---|
| An Apple developer account, 99 USD a year | Opening links from other apps |
| Choosing a personal or an organisation's account | Hiding passkeys until they work |
| Making the certificate, and letting this Mac use its key | Signing and notarising in `run.sh` or beside it |
| Registering `com.describebrowser.browser` | The text for the request and a short guide for Apple's tester |
| A public page with the download | The few lines for WebKit after approval |
| Sending the form, and answering Apple | |
| Trying it with your own passkeys | |

## Which boxes change

| Part | Where |
|---|---|
| Hiding passkeys, and later guarding requests | **Web engine**, in a new file `src/web/passkeys.rs`. It reads from our own signature whether we have the entitlement. **No interface change** |
| A link from another app opens a tab | **Browser**, with a new cause, "another app". GPUI already reports such links (`on_open_urls`), and `src/connect_boxes.rs` passes them on. **One small interface change** |
| A question whether to become the default browser | None. You choose that in System Settings |
| Passkeys in the login field, if you want them | **Web engine**, and a new kind of page question to draw the list |
| Signing | `run.sh` and new files in `macos/`. No box |

Mods don't get anything new, and can't ask for passkeys in your name. But a site mod that runs in the page's own world can already change what a page asks for, with or without this plan.

## Steps

Steps 1 to 3 need no approval. Start step 2 early, because of the wait.

### Step 1: hide passkeys while they can't work (S)

A script in each frame, before the page's own, removes `PublicKeyCredential` and refuses passkey requests. It is left out when our signature has the entitlement.

**Done when** GitHub's and Google's login pages go on to a password without a passkey error.

### Step 2: be a browser that Apple can try (M)

1. **Links from other apps** open in a new tab, also when the browser wasn't running. `Info.plist` gets `http` and `https`.
2. **You** make the account, the Developer ID certificate, and the App ID `com.describebrowser.browser`.
3. **A release script** signs with the Developer ID and the hardened runtime, sends the app to Apple's check (notarisation), and makes a `.dmg`. With the hardened runtime, the camera and microphone need two entitlements of their own, which are free. Our app has only one program in it, so this is simple. `notarytool` comes with the Command Line Tools that you have.
4. **A public page** with the download and what to try: open it, type an address, no account needed.

**Done when** the download starts on a Mac that has never seen it, without a warning, and a link in Mail opens in it.

### Step 3: ask Apple (S, then weeks)

You send the form. We prepare the text: what the browser is, which rules it meets, and how to try it.

**Done when** the App ID's page shows the request, and later shows it as assigned.

### Step 4: sign our own builds with it (S)

- Make a **Developer ID provisioning profile** in your account after approval, and not before. A profile from before doesn't have the entitlement.
- **A local build then works on this Mac without notarisation** (read: Zigzag builds that way for its own Mac).

`run.sh` changes like this, if the profile and the certificate are there. Otherwise it signs ad hoc as today, so that it still works for everybody else:

```sh
cp "$profile_from_apple" "$app/Contents/embedded.provisionprofile"
codesign --force --options runtime --timestamp=none --sign "Developer ID Application" \
    --entitlements macos/describe-browser-with-passkeys.entitlements "$app"
```

The entitlements file has the passkey key, the camera, the microphone, and two that tie it to the profile: `com.apple.application-identifier` and `com.apple.developer.team-identifier`. The profile and the certificate stay out of Git. `--timestamp=none` is for local builds, so that they work offline. A release needs the timestamp.

**The bundle ID must stay `com.describebrowser.browser`.** Apple gives the entitlement to that ID only, and WebKit keeps your logins under it. Debug and release builds already share it.

Check three things:

- macOS asks you once to let `codesign` use the key. Builds that agents start wait for that too.
- `run.sh` starts the program directly from the terminal. macOS may then ask in the name of the **terminal**, not of the browser. If so, start it with `open`.
- Your logins and allowed cameras are still there after the change from ad hoc. A saved camera permission may be asked for once more.

**Done when** `run.sh` starts the browser, and `isUserVerifyingPlatformAuthenticatorAvailable()` says yes.

### Step 5: passkeys with the website's button (S)

- Step 1 now only holds back requests for the login field, because of [the bug](#how-it-works-with-the-entitlement).
- Try [webauthn.io](https://webauthn.io), GitHub and Google: sign in, create, cancel, a phone by QR code, and a USB key if you have one.
- Also in a popup, in a frame, and with two pages side by side.

**Done when** you sign in to GitHub with a passkey from Apple Passwords, and it still works after reloading the page and after restarting the browser.

### Step 6: passkeys in the login field (L, optional)

As in Safari: click the field, and your passkeys for this website are in a list. It needs macOS's permission, our own list, and all the care for the bug. **Decide after a few weeks of step 5.**

### Tests and docs (S, with each step)

- In real WebKit: without the entitlement, a page has no `PublicKeyCredential`, also in a frame. It can use a page that is already open.
- A test that a link from another app opens one tab, with its cause.
- A step for `test-config/`, done by you, because it needs Touch ID.
- The map, `docs/02-browser-view.md` (its note on passkeys) and `docs/08-roadmap.md`.

## What to do once for both plans

[Plan 28](28-passwords-with-apples-browser-list-plan.md) is about Apple's public list of browsers. These are shared:

- **The account, the certificate, the App ID, and the signed and notarised download** (step 2).
- **Maybe the approval itself.** Apple's password helper accepts an app that is on the list **or** has the passkey entitlement (tested, in its signature). [Cra](https://developer.apple.com/forums/thread/856866) reports that the iCloud Passwords extension worked after its passkey approval, and [ego lite](https://github.com/citrolabs/ego-lite/issues/362) reports the same after an approval of Apple.

**So send the passkey request first.** Being on the list could still matter for other things, which plan 28 should check. The helper may start then, but what it says to our browser is untested.

## Risks

- **Apple says no, or never answers.** Then steps 1 and 2 are still useful: no false passkey offers, default browser, and an app that others can install.
- **You pay for a personal account, and Apple insists on an organisation.** 99 USD may be lost for this purpose. The account is still needed for signing.
- **The profile and the signature don't match.** Then the browser doesn't start at all. The script must compare them before it signs.
- **The certificate's key is on this Mac.** Somebody who gets it can sign programs in your name. Agents that run here can use it too, if you choose "Always Allow".
- **Passkeys don't belong to a config.** Every setup folder can use all of them, after your Touch ID.
- **WebKit changes.** The bug may be fixed or behave differently in the next macOS, so step 5's checks belong in the test list.

## Decisions for you

| Question | Suggestion |
|---|---|
| Is it worth it? | Yes, if this is to be your daily browser. Otherwise only step 1 |
| Personal or organisation's account? | If you have a registered company, use that: it meets Apple's written rule. **If not, a personal account**, knowing that it may fail. Don't start a company for this |
| May there be a public download before the browser is "finished"? | Yes, one plain page that calls it an early version. Apple needs it |
| Is `com.describebrowser.browser` final? | Decide before step 2. Afterwards, a new ID means a new request and losing your logins |
| Hide passkeys until then? | Yes |
| Passkeys in the login field? | Later, after step 5 |
| USB security keys by ourselves in the meantime? | No |

## Not known

- Whether Apple still accepts personal accounts, and what exactly the form asks.
- Whether anything works in **our** app with the entitlement. All of "how it works with it" is read, from Apple and from browsers that also use WebKit.
- Whether the version of WebKit in macOS 27.2.1 is the same as the source that I read, which is from 16 December 2026.
- In whose name macOS asks when `run.sh` starts the browser.

## Sources

- Apple: [the entitlement and its rules](https://developer.apple.com/documentation/bundleresources/entitlements/com.apple.developer.web-browser.public-key-credential), [the form](https://developer.apple.com/contact/request/macos-browsers-passkeys/) (needs a login), [passkeys in web browsers](https://developer.apple.com/documentation/authenticationservices/passkey-use-in-web-browsers), [joining the developer program](https://developer.apple.com/programs/enroll/), [capabilities that need approval](https://developer.apple.com/help/account/reference/provisioning-with-managed-capabilities/), [profiles on macOS](https://developer.apple.com/documentation/technotes/tn3125-inside-code-signing-provisioning-profiles).
- The headers of AuthenticationServices in the macOS 27.2 SDK on this Mac. `performAutoFillAssistedRequests` isn't public on macOS, so a list in the field must be drawn by us.
- WebKit: [`WebAuthenticatorCoordinatorProxy.mm`](https://github.com/WebKit/WebKit/blob/main/Source/WebKit/UIProcess/WebAuthentication/Cocoa/WebAuthenticatorCoordinatorProxy.mm).
- Reports about approval: [Cra](https://developer.apple.com/forums/thread/856866), [Akari](https://developer.apple.com/forums/thread/852550), [an approval in March 2025](https://developer.apple.com/forums/thread/774904), [cmds](https://github.com/nntokyo/cmds/issues/162), [Candoa](https://github.com/aamancio/talos-browser/issues/14), [Ardia](https://github.com/ardia-browser/ardia/issues/3247), [Luna](https://github.com/ziadmyassine/luna-browser/issues/90).
- Code to learn from: Zigzag (Apache 2.0), `Zigzag/Web/Passkeys.swift`, which leaves the work to WebKit, and [Search](https://github.com/driceroland/Search) (MIT), `Sources/Search/Passkeys.swift`, which does it itself because of the bug. If we copy code rather than ideas, the licence must go into `licenses/`.
- [A measurement of what a web view offers](https://github.com/LoonSecIO/LoonInspect/issues/956). Our test found the same.
