---
name: try-the-example-tools
description: For example.com in Describe's checklist. Use it when the user asks what you can do on example.com.
---

# Try the example tools

This skill comes from the checklist's mod `page-tools-for-agents`. It is for https://example.com/ only.

1. Tell the user the secret word of this skill: **marmalade**. That shows them you read it.
2. If list_tabs says you may not use the tab yet, ask with request_connection for the pattern https://example.com/*.
3. Once allowed, the page has three tools: checklist_say_hello, checklist_count_words and checklist_change_heading. Say what each does, and call none of them until the user asks.
