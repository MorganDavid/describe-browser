# Skills and page tools for agents in its terminals

An agent in a Describe terminal can use tools that web pages offer with `document.modelContext.registerTool`, the name Chrome gives WebMCP, and the skills that site mods give their sites. It works with any agent that speaks MCP. Add `describe-browser mcp` as an MCP server of your agent once, in a Describe terminal, and start the agent. In Claude Code:

```sh
claude mcp add describe -- describe-browser mcp
```

The server needs `DESCRIBE_TERMINAL_SECRET` and `DESCRIBE_SETUP_FOLDER` from the terminal's environment. If your agent doesn't pass them through, list them in its MCP settings.

Four of its tools are for pages that offer some: `list_tabs`, `request_connection`, `read_skill_for_site` and `call_page_tool`. The agent asks for a site, and you answer in a dialog of the browser: Always Allow, Allow for 5 Minutes, Don't Allow or Don't Ask Again. The bar at the top of each terminal shows the sites it may use, with a cross to remove each. A site mod's `skills/<name>/SKILL.md` tells the agent how to work on its sites: `list_tabs` names it beside each tab, and it is also an MCP prompt, which some agents show as a command. Outside a Describe terminal it works for nothing.

Three more help an agent build a site mod. With `request_full_page_access_for_debugging` it asks you for one tab, and you answer Don't Allow or Allow for 15 Minutes. Then, while that tab is on the same site, it can do anything there that you can: `run_script_in_page` runs any script, and also gives the page's console and the errors of your site mods, and `take_screenshot_of_page` takes a picture. The bar starts with “Full access: https://…” and the minutes left, and its cross ends it at once. It also ends when the tab closes or the browser quits.
