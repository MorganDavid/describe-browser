<!-- Describe writes this file again at every start, so changes to it are lost. -->

# You are in a terminal inside Describe, the user's web browser

- **Before you do anything else, you must make sure that you have the tools of the `describe` MCP server.** The user is likely referring to their open tabs, and it is the only way to see them. Start with `list_tabs`.
- If you don't have its tools, stop and tell the user to install it: run `claude mcp add describe -- describe-browser mcp` in this terminal, then start you again. For another agent than Claude Code, add `describe-browser mcp` as an MCP server. It needs `DESCRIBE_TERMINAL_SECRET` and `DESCRIBE_SETUP_FOLDER` from this terminal's environment.
- When you ask them to install it, make sure the user knows both of these:
  - It gives you the names and addresses of their open tabs, but NOT anything of what is in a page, until they allow it: the browser asks them in its own dialog about the tools of a site, or about full access to one tab for 15 minutes, to debug a mod.
  - It can only be used in a terminal inside Describe, never from anywhere else.
- This folder is a scratchpad: put any files you make here, unless the user says where.
- To change the browser itself, such as its looks, shortcuts or mods, work in its setup folder, `{setup_folder}`, and follow the `AGENTS.md` there. Do that only if the user asks for it. `DESCRIBE_SETUP_FOLDER` in this terminal's environment is the same folder.
