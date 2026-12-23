# 34. Releases in CI: plan

Written on 18 December 2026. Built the same day, up to the first release in CI: see [Steps](#steps).

**The goal: you push to a branch called `release`. GitHub runs the unit tests, builds the app, signs and notarises it, and publishes it as a GitHub release with your change notes. The website's Download button links straight to the newest `.dmg`. The same script also works on your Mac.**

This replaces "What the release script does" in [plan 31, step 1](31-ready-for-release-plan.md#1-signing-and-notarising). What you do once there (the certificate, keeping it safe) still applies, except that the notary password becomes an API key (below).

In this document, **tested** means on this Mac, **read** means in GitHub's or Apple's documentation, and **inferred** is my own reasoning.

## Summary

- **It's easy in CI.** All of signing and notarising is command line tools that GitHub's macOS runners already have (read). CI only adds about 10 lines that put the certificate in a temporary keychain.
- **One script does all of it**, `release.sh`, on your Mac or in CI. The workflow file only calls it.
- **Two problems while the repository is private:**
  - **Nobody else can download a private repository's releases.** Users would need a GitHub account with access. See [Where users download it](#where-users-download-it).
  - **The free plan has about 200 minutes of macOS a month.** See [GitHub's limits](#githubs-limits). Once the repository is public, it costs nothing.

## How you make a release

1. On `main`, set the new version in `Cargo.toml` (`0.2.0`), and write the notes under `## 0.2.0` in `CHANGELOG.md`. Commit.
2. Run the browser tests locally (`cargo test`), which CI can't run.
3. `git push origin main:release`. That is the button.
4. About 15–30 minutes later (inferred, measure it), the release is on `github.com/MorganDavid/change-browser/releases`, and the website's link gives the new `.dmg`.

If it fails, nothing is published. Fix it on `main` and push to `release` again, or press **Re-run** on the workflow if it was GitHub's fault (such as Apple's notary service being slow).

Pushing to `main` never makes a release.

### Why a branch, and not a tag or a button

All three work. A branch is what you asked for, and `git push origin main:release` is one command. The workflow also gets a **Run workflow** button (`workflow_dispatch`), limited to the `release` branch, for trying again without a new commit.

### Safety checks, before the slow part

`release.sh` stops within seconds, before building, if:

- the working folder has changes that aren't committed
- a tag `v0.2.0` already exists: you forgot to change the version
- `CHANGELOG.md` has no `## 0.2.0` section, or it's empty

## Change notes: `CHANGELOG.md`

One file at the top of the repository, newest first:

```markdown
# Changes

## 0.2.0

- Tabs that you haven't used for an hour are unloaded, to save memory.
- Fixed: …

## 0.1.0

- The first release.
```

`release.sh` takes the section of the version that it releases, and that becomes the text of the GitHub release.

Decided: `CHANGELOG.md`. Why a file and not GitHub's release page: it's written and reviewed with the code in the same commit, an agent can write it from the commits, and it stays in the repository if you ever leave GitHub. The website can show the same file later.

## What `release.sh` does

The part of `run.sh` that makes the `.app` moves to `make-app.sh`, which both use, so a release is the same app that you test with `run.sh --release`.

1. **Checks** (above).
2. **Unit tests:** `cargo test --locked --bin change-browse` and `--test pinned_versions`, as `unit-tests.yml` does now.
3. **Build:** `cargo build --locked --release` and `make-app.sh`. Stop if uBlock Origin Lite or TypeScript couldn't be downloaded (`run.sh` carries on without them, which is right only while developing).
4. **Version:** put `0.2.0` from `Cargo.toml` into `Info.plist`, as both `CFBundleShortVersionString` and `CFBundleVersion`.
5. **Sign** with the hardened runtime and `macos/entitlements.plist` (camera and microphone), as in plan 31. The identity is the one called "Developer ID Application" in the keychain, so the script needs no name.
6. **Start the signed program:** `change-browse check` on an empty folder. Without a browser open, `check` can only say that it couldn't tell (exit code 2), not run the templates' mods: it asks the open browser (tested). But macOS kills a program that its signature doesn't allow before it prints anything, so an exit code of 2 or less shows that the hardened runtime lets it start. That QuickJS and the mods work in it, you try by hand (step 4 below).
7. **Disk image:** `change-browse.dmg` with a link to Applications, signed too.
8. **Notarise and staple:** `xcrun notarytool submit … --wait`, then `xcrun stapler staple`. On failure it prints `notarytool log`.
9. **Check like a stranger's Mac:** `spctl` on the image and on the app inside.
10. **Publish, only with `--publish`.** Decided: published at once, not as a draft. `gh release create v0.2.0 change-browse.dmg --title 0.2.0 --notes-file <the section>`. This also makes the tag, on the commit that was built.

### Locally

- `./release.sh` does steps 1–9 and leaves `target/release/change-browse.dmg`. Good for trying a release without publishing it.
- `./release.sh --publish` publishes too, with your `gh` login. Use it if CI is down or out of minutes.
- It needs: the certificate in your keychain, and a notary login. Either the keychain profile `change-browse-notary` from plan 31, or the API key below in environment variables. The script uses the API key if it is set.

### The notary login: an API key

In CI, use an **App Store Connect API key** instead of your Apple ID and an app-specific password (read). You can revoke it on its own, it can't sign in to your Apple account, and it doesn't break when you change your password.

Make it at appstoreconnect.apple.com → Users and Access → Integrations → App Store Connect API → Team Keys, with the role **Developer**. You get a `.p8` file (only once), a key ID and an issuer ID. `notarytool` takes them as `--key`, `--key-id` and `--issuer`.

## The workflow: `.github/workflows/release.yml`

```yaml
name: Release
on:
  push:
    branches: [release]
  workflow_dispatch:
concurrency: release          # Never two at once.
permissions:
  contents: write             # To make the tag and the release.
jobs:
  release:
    if: github.ref == 'refs/heads/release'
    runs-on: macos-15         # Apple Silicon, like unit-tests.yml.
    environment: release      # The secrets are only given to this branch.
    timeout-minutes: 60
    steps:
      - uses: actions/checkout@v4
      - run: rustup show active-toolchain || rustup toolchain install
      - uses: Swatinem/rust-cache@v2
      - name: Put the certificate in a keychain of its own
        run: ./put-certificate-in-ci-keychain.sh
        env: { … the two certificate secrets … }
      - name: Build, sign, notarise and publish
        run: ./release.sh --publish
        env: { GH_TOKEN: ${{ github.token }}, … the three API key secrets … }
```

`put-certificate-in-ci-keychain.sh` is about 10 lines: `security create-keychain`, `import` the `.p12`, `set-key-partition-list` so that `codesign` can use it without asking, and add it to the keychains that are searched. The runner is thrown away afterwards. I'd write this ourselves rather than use a third party's action, which would see the certificate.

### Secrets

In the repository's Settings → Environments → **release**, with "Deployment branches" set to `release` only. Then a workflow on any other branch can't read them, even one that someone changes in a pull request later, once the repository is public.

**But environments in a private repository need a paid plan, such as GitHub Pro** (read). On the Free plan, while the repository is private, they are repository secrets instead (Settings → Secrets and variables → Actions), and `release.yml` has no `environment:` line. Any workflow in the repository could read them, which is fine while you are the only one who can push. **Before the repository is public, move them into the environment.**

- `DEVELOPER_ID_CERTIFICATE_P12_BASE64`: the `.p12` from plan 31, as `base64 -i cert.p12`
- `DEVELOPER_ID_CERTIFICATE_PASSWORD`
- `NOTARY_API_KEY_P8_BASE64`, `NOTARY_API_KEY_ID`, `NOTARY_API_ISSUER_ID`

Anyone who can push to `release` can publish a signed app as you. Today that is only you. When the repository is public, protect the branch so only you can push to it.

## Where users download it

**The link on the website:**

`https://github.com/MorganDavid/change-browser/releases/latest/download/change-browse.dmg`

GitHub sends this to the newest release's file of that name (read), so the website never changes. That's why the file has no version in its name. The version is on the release page and in About change-browse.

**The releases page:** `https://github.com/MorganDavid/change-browser/releases`, with the notes of each version. Link to it from the website as "What's new" or "Older versions".

**Plan 31's Check for Updates** can open either the website's download page, as planned, or this releases page.

**But only once the repository is public.** Releases of a private repository need a login with access (read). Three choices:

1. **Make the repository public before the first release.** Nothing else to build. You said it will be open source soon. *(Decided: the repository stays private until then. Releases made before that are only for you.)*
2. **A second, public repository only for releases**, such as `MorganDavid/change-browse-releases`, with no code. The workflow publishes there with a fine-grained token that can only write to that repository. The link becomes `…/change-browse-releases/releases/latest/download/change-browse.dmg`. Switch back when the code is public. About an hour more work.
3. Put the file on the website's own hosting. More parts, and a third place to keep in step. Not worth it.

## GitHub's limits

- **Public repository:** the standard runners, macOS included, are free and unlimited (read).
- **Private repository, Free plan:** 2,000 minutes a month, and a minute of macOS counts as 10. So **about 200 minutes of macOS a month** ([GitHub's billing docs](https://docs.github.com/en/billing/managing-billing-for-github-actions/about-billing-for-github-actions)). Some posts say GitHub changed this into a dollar amount in 2026; I couldn't confirm it, so check [the billing page](https://docs.github.com/en/billing/concepts/product-billing/github-actions) before relying on it.
- What that means while private (inferred, measure the first run):
  - A release: about 15–30 minutes, of which notarising is a few. The Rust cache makes later ones shorter.
  - **`unit-tests.yml` also runs on macOS, on every push to `main`.** At 10–15 minutes each, that is the whole month in about 15 pushes, and then releases fail too. So, decided: while the repository is private, `unit-tests.yml` runs only with its button. The unit tests run in CI only as part of a release, inside `release.sh`, so every release is still tested. You run them locally while working. When the repository is public, turn on pushes to `main` and pull requests again.
  - Out of minutes: run `./release.sh --publish` on your Mac.
- Other limits are far away: a file in a release can be 2 GB, the cache 10 GB, and a job 6 hours.

## Done so far

On 18 December 2026:

- **The certificate.** "Developer ID Application" is in the login keychain of your Mac, with its private key, until 17 January 2028. `security find-identity -v -p codesigning` finds it (tested).
  - It wasn't valid at first: Apple's intermediate certificate was missing. `DeveloperIDG2CA.cer` from apple.com/certificateauthority, imported into the login keychain, fixed it.
  - Made with Keychain Access, which macOS now hides: `open -a "Keychain Access"`, then in the menu bar Keychain Access → Certificate Assistant → Request a Certificate From a Certificate Authority, saved to disk, and uploaded at developer.apple.com as Developer ID Application, G2 Sub-CA.
  - Exported with its key to a `.p12`, for CI.
- **The notarisation key.** An App Store Connect API team key with the role Developer. Its Key ID is `TMFQBWPMZ4`.
- **Notarising from your Mac.** The keychain profile `change-browse-notary` holds the API key, so `release.sh` uses `--keychain-profile change-browse-notary` locally. `xcrun notarytool history --keychain-profile change-browse-notary` works (tested). Only Command Line Tools are needed, not Xcode: `xcrun notarytool`.
- **The GitHub secrets**, as repository secrets, because the repository is private on the Free plan (see [Secrets](#secrets)): `DEVELOPER_ID_CERTIFICATE_P12_BASE64`, `DEVELOPER_ID_CERTIFICATE_PASSWORD`, `NOTARY_API_KEY_P8_BASE64`, `NOTARY_API_KEY_ID` and `NOTARY_API_ISSUER_ID` (tested with `gh secret list`).

Not done yet:

- **Put the `.p8` and the `.p12` with its password in your password manager, and delete the files.** Apple lets you download the `.p8` only once.
- Before the repository is public: move the secrets into the `release` environment.

## Steps

1. Apple, once (you, as the account holder): the Developer ID certificate and its `.p12` (plan 31), and the API key. **Done**, see [Done so far](#done-so-far).
2. `make-app.sh`, shared by `run.sh` and `release.sh`. Check that `run.sh` works as before. **Done.** It also sets the version in `Info.plist` from `Cargo.toml` in every build, not only releases, so `Cargo.toml` is its only owner.
3. `macos/entitlements.plist`, and `release.sh` without `--publish`. Try it on your Mac: the image opens on another user account without a warning. **Done, except the other account.** `./release.sh` made, signed and notarised `change-browse.dmg` (42 MB) in under 5 minutes on this Mac, with the Rust cache warm, and `spctl` accepts the image and the app inside as "Notarized Developer ID" (tested).
4. **Try the hardened build by hand before the first release:** pages, mods, camera, microphone, downloads. *Not done: open `target/release/change-browse.dmg`, drag the app to Applications, and try these.*
5. `CHANGELOG.md`, and `--publish`. **Built**; `--publish` not tried yet.
6. `put-certificate-in-ci-keychain.sh`, `release.yml`. **Built**, not run yet. The secrets are repository secrets until the repository is public. The script also imports Apple's intermediate certificate, which was missing on this Mac too.
7. Change `unit-tests.yml` to its button only (**done**). Then a first release, `0.2.0`, and measure its minutes. *Not done: you set the version and its notes, and push to `release`.*
8. When describebrowser.com exists: its Download button, and a link to the releases page. Until then, the releases page is where people download it.
9. README: how to make a release, in a few lines. **Done.**

**Test:** the checks of step 1 of the script are a small shell function each; try them by hand (a tag that exists, no notes). A release is its own test: `spctl` must pass, and the image is opened on another account. Nothing here changes `src/`, so no boxes or interfaces change.

## Questions

None left.

Decided on 18 December 2026: the repository stays private for now, and releases go to its own releases page, where only you can download them. That is enough to build and try the whole process before anything is released to the public. When the repository is public, the same link works for everyone, with no change. The unit tests run in CI only for releases, a release is published at once, the notes go in `CHANGELOG.md`, and the website will be describebrowser.com, which doesn't exist yet.
