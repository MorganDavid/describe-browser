// Three tools on example.com, for the checklist's steps about page tools. An agent in the
// terminal sees them with list_tabs of `describe-browser mcp`, once you allowed the site, and
// calls them with call_page_tool. It runs in the page's own world ("world": "MAIN"), where
// Describe defines document.modelContext.registerTool, so everything is inside a function:
// every script there shares the page's globals.
(() => {
  // When you save this file, it runs again in pages that are open. Then the tools of the run
  // before are taken away first, or their names would be taken.
  window.checklistPageTools?.abort();
  const stop = new AbortController();
  window.checklistPageTools = stop;
  const options = { signal: stop.signal };

  document.modelContext.registerTool({
    name: "checklist_say_hello",
    description: "Says hello to someone, and which page answered. For trying page tools in Describe's checklist.",
    inputSchema: {
      type: "object",
      properties: { name: { type: "string", description: "Who to greet." } },
      required: ["name"],
    },
    annotations: { readOnlyHint: true },
    execute: ({ name }) => `Hello, ${name}! This answer came from the page ${location.href}.`,
  }, options);

  document.modelContext.registerTool({
    name: "checklist_count_words",
    description: "Counts the words that the page shows.",
    inputSchema: { type: "object", properties: {} },
    annotations: { readOnlyHint: true },
    execute: () => ({ words: document.body.innerText.split(/\s+/).filter(Boolean).length }),
  }, options);

  // The draft's shape, which feeds the same list.
  window.toolManager.registerTool({
    name: "checklist_change_heading",
    naturalLanguageProperties: {
      description: "Replaces the page's heading with this text, or puts one at the top, so that you see the call happen.",
      inputSchema: {
        type: "object",
        properties: { text: { type: "string" } },
        required: ["text"],
      },
    },
    execute: ({ text }) => {
      // example.com has had a heading, and has none now: then it gets one, at the top.
      let heading = document.querySelector("h1");
      if (!heading) {
        heading = document.createElement("h1");
        document.body.prepend(heading);
      }
      heading.textContent = text;
      return `The heading is now: ${text}`;
    },
  }, options);
})();
