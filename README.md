<div align="center">

<img src="logo.svg" width="128" alt="Describe logo">

# Describe

**The browser you change by asking.**

Tell your AI agent what you want your browser to look like or do, and it builds it.<br>
Free and open source.

<a href="https://github.com/MorganDavid/describe-browser/releases/latest/download/Describe.dmg"><img src="docs/images/readme/download-for-mac.svg" width="220" alt="Download for Mac"></a>

<sub>Apple silicon, macOS 14 or later</sub>

[Website](https://describebrowser.com) · [About](#about) · [Change your browser](#change-your-browser) · [Get help](#my-agent-isnt-doing-what-i-expect) · [Build from source](#build-from-source)

</div>

## You ask. Your browser changes.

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

These are all the same browser, running different mods.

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

### View mods: what you see

They draw the window: the tab list, the address bar, the history page, a panel of your own. The interface is drawn on the GPU with [GPUI](https://gpui.rs), not in a web page.

> *"Add a home button next to reload."*

### Data mods: what the browser remembers and decides

They keep data, such as your history and the order of your tabs, and react when something happens. They can also decide where a link opens, which tab comes next or where a download goes.

> *"Save PDFs to my Papers folder."*

### Site mods: how websites look and work

They are web extensions that restyle, block or add things on the sites you choose. uBlock Origin Lite is already included. Site mods need macOS 15.4 or later.

> *"Hide Shorts on YouTube."*

Layout, colours and keyboard shortcuts are plain JSON files, so your agent can change those too.

## My agent isn't doing what I expect

[Open an issue](https://github.com/MorganDavid/describe-browser/issues/new) and tell us:

- what you asked for
- what you got instead, with a screenshot if you can see the problem
- which agent and model you used

**A transcript of the conversation helps the most.** It shows us what your agent read and where it went wrong, which is often something our guide should have explained. In Claude Code, `/export` saves one.

Issues are public. Before you post a transcript, remove passwords, API keys, private web addresses and anything else you wouldn't want strangers to read.

## Build from source

You need Rust and [Zig](https://ziglang.org) 0.17, which builds [Ghostty](https://ghostty.org) for the terminals.

```sh
brew install zig
./run.sh
```

- [Architecture map](docs/architecture.html): how the code is split up
- [Skills and page tools](docs/page-tools-for-agents-in-terminals.md): let an agent in Describe's terminal work with the pages you have open

## Licence

[Apache License 2.0](LICENSE). Bundled fonts, icons, Ghostty and uBlock Origin Lite keep their own licences, in [`licenses/`](licenses).
