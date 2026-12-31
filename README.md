<div align="center">

<img src="logo.svg" width="128" alt="Describe logo">

# Describe

**A browser where you and your agent can change every detail.**

Everything is a mod. Your agent can change almost any behaviour or UI through GPUI-shell. Just point any agent at the config folder and it will know what to do!

Free and open source, for macOS Apple silicon.

<a href="https://github.com/MorganDavid/describe-browser/releases/latest/download/Describe.dmg"><img src="docs/images/readme/download-for-mac.svg" width="220" alt="Download for Mac"></a>

[Website](https://describebrowser.com) · [About](#about) · [Change your browser](#change-your-browser) · [Get help](#my-agent-isnt-doing-what-i-expect) · [Build from source](#build-from-source)

</div>

## Some browsers made with Describe

<table>
<tr>
<td width="50%" valign="top">
<pre><b>&gt; Make me Windows 98 Internet Explorer</b></pre>
<img src="docs/images/readme/windows-98.webp" alt="Describe as Internet Explorer on Windows 98, with a blue title bar, grey toolbar buttons and a status bar">
<br><br>
<pre><b>&gt; Give me vertical tabs</b></pre>
<img src="docs/images/readme/vertical-tabs.webp" alt="Describe with its tabs in a sidebar on the left">
</td>
<td width="50%" valign="top">
<pre><b>&gt; Make me Arc</b></pre>
<img src="docs/images/readme/arc.webp" alt="Describe looking like Arc, with a lilac sidebar, pinned sites as tiles and the page in a rounded frame">
<br><br>
<pre><b>&gt; Put my tabs along the top</b></pre>
<img src="docs/images/readme/horizontal-tabs.webp" alt="Describe with its tabs and address in one row along the top">
</td>
</tr>
</table>

## Change your browser

1. [Download Describe](https://github.com/MorganDavid/describe-browser/releases/latest/download/Describe.dmg) and open it. You start with vertical or horizontal tabs.
2. Start Claude Code, Codex or another coding agent in your setup folder:

   ```sh
   cd ~/.config/describe-browser && claude
   ```

3. Ask for something. The window updates when your agent saves, and your pages stay open.

If a change goes wrong, choose **Mods → Restart in Safe Mode**. Your tabs and your files stay.

## About

Describe is a WebKit browser for macOS. A Rust core looks after pages, tabs and storage. Nearly everything around the page is a mod: a small folder of JavaScript or CSS that you or your agent can edit. There are three types.

### View mods

They draw the window: the tab list, the address bar, the history page, a panel of your own. The interface is drawn on the GPU with [GPUI](https://gpui.rs), not in a web page.

> *"Add a home button next to reload."*

### Data mods

They keep data, such as your history and the order of your tabs, and react when something happens. They can also decide where a link opens, which tab comes next or where a download goes.

> *"Save PDFs to my Papers folder."*

### Site mods

They are web extensions that restyle, block or add things on the sites you choose. uBlock Origin Lite is already included. Site mods need macOS 15.4 or later.

> *"Hide Shorts on YouTube."*

Layout, colours and keyboard shortcuts are plain JSON files, so your agent can change those too.

## Terminals and MCP

Press <kbd>Cmd</kbd>+<kbd>J</kbd> for a terminal beside the page, powered by [Ghostty](https://ghostty.org). Over MCP, an agent running in it can use the [tools and skills](docs/page-tools-for-agents-in-terminals.md) that websites and site mods offer, on the sites you allow:

```sh
claude mcp add describe -- describe-browser mcp
```

## My agent isn't doing what I expect

[Open an issue](https://github.com/MorganDavid/describe-browser/issues/new) with what you asked for, what you got and, if possible, a transcript with anything private removed.

## Build from source

You need Rust and [Zig](https://ziglang.org) 0.17, which builds [Ghostty](https://ghostty.org) for the terminals.

```sh
brew install zig
./run.sh
```

The [architecture map](docs/architecture.html) shows how the code is split up.

## Licence

[Apache License 2.0](LICENSE). Bundled fonts, icons, Ghostty and uBlock Origin Lite keep their own licences, in [`licenses/`](licenses).
