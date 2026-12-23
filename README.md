# Describe

**Describe your ideal browser.** Describe is an open-source macOS browser you change with any AI agent. Ask Claude Code, Codex or another agent for a feature, such as horizontal tabs, a Windows 98 look or a new sidebar, and it is built on a secure, modular core while you watch. The agent only writes the parts around the page. Web pages, logins and site security stay in a Rust core it can't change. Ad blocking with uBlock Origin Lite is built in.

```sh
./run.sh                    # setup folder: ~/.config/describe-browser/
cd ~/.config/describe-browser && claude   # then ask for a change
```

## How it fits together

- **Rust core.** Owns tabs, pages, storage, shortcuts and safety. Mods can't lose your tabs, and Safe Mode always works.
- **GPUI draws the window.** Web pages are `WKWebView`s placed behind the GPUI interface, so menus can float over them.
- **gpui-shell runs the mods.** Each mod is plain JavaScript, with no compile step. gpui-shell runs it in QuickJS and turns what it describes into GPUI elements, styled with gpui-component.
- **Mods do the rest.** View mods draw panels, such as the tab list. Data mods own data, such as tab order or bookmarks, and never draw. Site mods change websites.
- **`layout.json`** says where each mod and the page go. Saving any file updates the window without reloading pages.
- **Agents check their work** with `describe-browser check`, `config-problems` and `shot`.

The code is split into black boxes with clear inputs and outputs: see the [architecture map](docs/architecture.html).

## Licence

[Apache License 2.0](LICENSE). Bundled fonts, icons and uBlock Origin Lite keep their own licences, in [`licenses/`](licenses).
