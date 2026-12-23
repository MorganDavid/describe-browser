# Describe

[Describe](https://describebrowser.com) is an open-source macOS WebKit browser which is heavily customizable using [GPUI-shell](https://github.com/longbridge/gpui-kit/tree/main/crates/shell). Most functionality is built through JavaScript Mods which can change UI, modify pages via web extensions or store and maniplulate data in SQLite.

All UI is drawn by [GPUI](https://gpui.rs) in Rust, so you get the peformance and memory benefits of Rust, with the simplicity of JavaScript.

Ask Claude Code, Codex or another agent for a feature, such as horizontal tabs, a Windows 98 look or to hide YouTube Shorts. 

To build it you need Rust and [Zig](https://ziglang.org) 0.17 (`brew install zig`), which builds [Ghostty](https://ghostty.org) for the terminals. The first build takes a few minutes longer for that.

```sh
./run.sh                    # setup folder: ~/.config/describe-browser/
cd ~/.config/describe-browser && claude   # then ask for a change
```

## How it fits together

- **Rust core.** Owns tabs, pages, storage, shortcuts and safety. Mods can't lose your tabs, and Safe Mode always works.
- **GPUI draws the window.** Web pages are `WKWebView`s placed behind the GPUI interface, so menus can float over them.
- **gpui-shell runs view and data mods.** Each one is plain JavaScript, with no compile step. gpui-shell runs it in QuickJS and turns what it describes into GPUI elements, styled with gpui-component.
- **Mods do the rest.** View mods draw panels, such as the tab list. Data mods own data, such as tab order or history, and never draw. Site mods change websites.
- **`layout.json`** says where each mod and the page go. Saving a view mod or `layout.json` updates the window without reloading pages.
- **Updates.** Describe → Check for Updates… opens [describebrowser.com](https://describebrowser.com) in a new tab. Like Quit, Load Config and Restart in Safe Mode, it is built in, so it works with any config.
- **Agents check their work** with `describe-browser check`, `config-problems` and `shot`.

The code is split into black boxes with clear inputs and outputs: see the [architecture map](docs/architecture.html).

## Licence

[Apache License 2.0](LICENSE). Bundled fonts, icons, Ghostty and uBlock Origin Lite keep their own licences, in [`licenses/`](licenses).
