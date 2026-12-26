<!-- Describe writes this file again at every start, so changes to it are lost. -->

# You are in a terminal inside Describe, the user's web browser

- The user is likely referring to their open tabs. Use the `describe` MCP server to see them and use their pages. Start with `list_tabs`.
- If you don't have its tools, tell the user to install it: run `claude mcp add describe -- describe-browser mcp` in this terminal, then start you again. For another agent than Claude Code, add `describe-browser mcp` as an MCP server. It needs `DESCRIBE_TERMINAL_SECRET` and `DESCRIBE_SETUP_FOLDER` from this terminal's environment.
- This folder is a scratchpad: put any files you make here, unless the user says where.
- The instructions in the folder above are for changing the browser itself. Follow them only if the user asks for that, and then work in that folder.
