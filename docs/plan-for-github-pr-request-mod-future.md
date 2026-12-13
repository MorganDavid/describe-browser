# Future plan: a mod that lists GitHub pull requests

**Status: not started.** Written on 12 December 2026. Nothing here has been built or tested.

## The goal

You ask an agent: "show me all my GitHub PRs that are ready for review, and refresh them every 5 minutes". It writes a mod that does this, **without changing the browser**.

The browser needs a few general abilities first. None of them should know about GitHub.

## The idea

The mod asks the browser to fetch `github.com/pulls`. The browser sends the request with the login you already have in your tabs, and gives the mod only the reply.

There is no GitHub CLI, because this is a browser and not a terminal. There is also no token to set up.

## What exists and what is missing

| Needed | Now |
|---|---|
| Repeating timer | **Works in principle.** gpui-shell provides `cx.timer.every(ms, handler)`. No mod or test here uses it, and the mod-writing skill doesn't mention it |
| Draw a list, and open a PR in a tab | **Yes**, with `openTab(url)` |
| Fetch a page as the logged-in user | **No.** Mods have no network access |
| Approve what a mod may do | **No** |
| Stay logged in after a restart | **No.** Cookies are only in memory (`nonPersistentDataStore` in `src/web.rs`) |
| Know whether the window is visible | **No** |
| Refresh with no panel in the layout | **No.** This needs data mods |

## The new function: `fetchUsingMyWebsiteLogin`

The name is a suggestion. It is a regular fetch that includes the cookies a tab would send to that address, and no others.

```js
const reply = await fetchUsingMyWebsiteLogin(url, {
  headers: { Accept: "application/json" },
});
// { status: 200, contentType: "application/json", body: "…" }
```

```mermaid
sequenceDiagram
    participant Mod
    participant Browser
    participant GitHub
    Mod->>Browser: fetchUsingMyWebsiteLogin(url)
    Browser->>Browser: Is this mod approved for this address?
    Browser->>GitHub: GET, with the cookies for this address
    GitHub-->>Browser: Reply
    Browser->>Browser: Save any new cookies
    Browser-->>Mod: Status, content type and body only
```

It only downloads the reply. No page opens and no JavaScript runs, so sites that build their content with JavaScript may return almost nothing. Some sites may block it as a bot.

It is separate from a regular `fetch`, because "can use the internet" and "can act as me" need separate approvals.

### Mods never see cookies

1. No function reads cookies. They stay in Rust.
2. The reply has only the status, content type and body. Headers such as `Set-Cookie` are left out.
3. New cookies in a reply are saved in the browser. Otherwise, a site that replaces your session cookie could log out your tabs.
4. A mod can't set the `Cookie`, `Authorization` or `Host` headers.
5. Every redirect is checked. The request stops if one leads somewhere the mod isn't approved for.
6. Errors and logs never contain cookies.

### Approval

- The mod lists the addresses it needs in `mod.json`, and you approve them once. If the list grows, you are asked again.
- An approval covers **a path, not a whole site**: `github.com/pulls`, not `github.com`.
- Only `GET` is allowed. This blocks the normal ways to merge, comment or change settings. A badly designed site could still change something on a `GET`.

```json
{
  "type": "view",
  "entry": "main.js",
  "core": "1",
  "fetchUsingMyWebsiteLogin": ["https://github.com/pulls"]
}
```

**What this can't prevent:** an approved mod can read whatever the reply contains, including the names of private repositories. It could also send that elsewhere, for example inside an address given to `openTab`. The approval must therefore say clearly what the mod will be able to read.

## The mod

It asks for the same search you could type on GitHub:

```
is:pr is:open archived:false author:@me draft:false sort:updated-desc
```

"Ready for review" here means **your own open PRs that aren't drafts**. For PRs waiting for your review, replace `author:@me` with `user-review-requested:@me`.

| Situation | What the mod does |
|---|---|
| Starts | Fetches at once, then every 5 minutes |
| A fetch is still running | Skips this turn |
| Window is hidden | Pauses, and catches up when it is visible again |
| 200 with JSON | Shows the list. A click opens the PR in a tab |
| 404 | GitHub's likely sign that you aren't logged in. Shows a button that opens `https://github.com/login` |
| Any other status, or a reply it can't read | Keeps the old list, and shows the error and the time of the last update |

### What GitHub returns

Zen Browser's [GitHub live folder](https://github.com/zen-browser/desktop/blob/dev/src/zen/live-folders/providers/GithubLiveFolder.sys.mjs) does the same thing, with the browser's cookies and no token. From its code:

- With `Accept: application/json`, the list is in `payload.pullsDashboardSurfaceContentRoute.results`.
- Each PR has `title`, `number`, `repoNameWithOwner`, `permalink` and `author.displayLogin`.
- GitHub may return HTML instead, so Zen can read that too. Our mods have no HTML parser.

**This JSON is undocumented, so GitHub can change it without warning.** That would need a fix in the mod, not in the browser.

## Why not GitHub's GraphQL API?

It would work, and it is documented and stable. But `api.github.com` needs a token and doesn't accept the website's login, so each user would have an extra setup step.

Keep it as the fallback if the website's reply changes too often. It would need network access per host (`net`), and tokens in the Keychain (`secrets`) that the browser adds itself, so mods never see them.

## Order of work

1. **Try the request.** Check that WebKit's cookies work outside a page, and that GitHub returns JSON. Everything else depends on this, so do it first.
2. **Keep logins after a restart.** This is useful without the mod too.
3. **Approvals** for mods, with a way to take them back.
4. **`fetchUsingMyWebsiteLogin`**, with tests for every rule in [Mods never see cookies](#mods-never-see-cookies).
5. **Timers and window visibility.** Test that timers work, and that a reloaded mod's old timers stop. Tell mods whether the window is visible.
6. **Update the mod-writing skill**, then ask an agent for this mod without helping it.

## Black boxes this would change

| Box | Change |
|---|---|
| Web engine | Makes the request. It already owns cookies, so they never leave it |
| Core API | Offers the new function and window visibility to mods |
| Mod finder | Reads the addresses listed in `mod.json` |
| Approvals (new) | The only owner of what you have allowed each mod to do |

Update `docs/architecture.html` in the same change.

## Questions to decide

- What does the approval look like, and where do you take it back?
- If a mod's code changes after you approved it, should you be asked again?
- What is the shortest refresh time the browser allows, so that mods don't overload a site?
- Should the list still be there after a restart? That needs `core/storage`.
