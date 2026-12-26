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

## Skills and page tools for agents in its terminals

An agent in a Describe terminal can use tools that web pages offer with `document.modelContext.registerTool`, the name Chrome gives WebMCP, and the skills that site mods give their sites. It works with any agent that speaks MCP. Add `describe-browser mcp` as an MCP server of your agent once, in a Describe terminal, and start the agent. For example:

```sh
claude mcp add describe -- describe-browser mcp   # Claude Code
```

```toml
# ~/.codex/config.toml. Codex passes only a few variables to an MCP server, unless they are listed.
[mcp_servers.describe]
command = "describe-browser"
args = ["mcp"]
env_vars = ["DESCRIBE_TERMINAL_SECRET", "DESCRIBE_SETUP_FOLDER"]
```

Other agents take the same command in their MCP settings: `{ "command": "describe-browser", "args": ["mcp"] }`. The server needs `DESCRIBE_TERMINAL_SECRET` and `DESCRIBE_SETUP_FOLDER` from the terminal's environment: if your agent passes only some variables to MCP servers, list these two.

It has four tools: `list_tabs`, `request_connection`, `read_skill_for_site` and `call_page_tool`. The agent asks for a site, and you answer in a dialog of the browser: Always Allow, Allow for 5 Minutes, Don't Allow or Don't Ask Again. The bar at the top of each terminal shows the sites it may use, with a cross to remove each. A site mod's `skills/<name>/SKILL.md` tells the agent how to work on its sites: `list_tabs` names it beside each tab, and it is also an MCP prompt, which some agents show as a command. Outside a Describe terminal it works for nothing.

The code is split into black boxes with clear inputs and outputs: see the [architecture map](docs/architecture.html).

## Licence

[Apache License 2.0](LICENSE). Bundled fonts, icons, Ghostty and uBlock Origin Lite keep their own licences, in [`licenses/`](licenses).
