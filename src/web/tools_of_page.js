// Lets a page offer tools to an agent in a Describe terminal, with the names that WebMCP gives
// them. It runs in the page's own world, in the top frame, before the page's own scripts. The
// page can change all of it, which is fine: an agent only reaches a page that the user allowed,
// and Rust checks that before it asks. See plans/40-page-tools-over-mcp-plan.md.
(() => {
  if (!isSecureContext || window !== top) return;
  const NAME_OF_THE_WAY_IN = "__describePageTools";
  if (Object.hasOwn(globalThis, NAME_OF_THE_WAY_IN)) return;

  /** By name: { name, title, description, inputSchema, annotations, execute }. */
  const toolsByName = new Map();
  const isAllowedName = (name) => typeof name === "string" && /^[A-Za-z0-9_.-]{1,128}$/.test(name);

  const addTool = (tool, options) => {
    if (!isAllowedName(tool.name)) {
      throw new TypeError("A tool's name must be 1 to 128 ASCII letters, digits, _, - or .");
    }
    if (typeof tool.execute !== "function") {
      throw new TypeError(`The tool ${tool.name} has no execute function.`);
    }
    if (toolsByName.has(tool.name)) {
      throw new DOMException(`A tool named ${tool.name} is already registered.`, "InvalidStateError");
    }
    const signal = options?.signal;
    if (signal?.aborted) return;
    toolsByName.set(tool.name, tool);
    signal?.addEventListener("abort", () => {
      if (toolsByName.get(tool.name) === tool) toolsByName.delete(tool.name);
    }, { once: true });
  };

  // Chrome's shape, the one in our docs.
  const registerToolOfModelContext = (tool, options) => {
    if (typeof tool !== "object" || tool === null) throw new TypeError("A tool must be an object.");
    addTool({
      name: tool.name,
      title: tool.title,
      description: tool.description,
      inputSchema: tool.inputSchema,
      annotations: tool.annotations,
      execute: tool.execute,
    }, options);
  };
  // The WebMCP draft's shape, which feeds the same list.
  const registerToolOfToolManager = async (tool, options) => {
    if (typeof tool !== "object" || tool === null) throw new TypeError("A tool must be an object.");
    const properties = tool.naturalLanguageProperties ?? {};
    addTool({
      name: tool.name,
      title: properties.title,
      description: properties.description,
      inputSchema: properties.inputSchema,
      annotations: properties.annotations,
      execute: tool.execute,
    }, options);
  };

  const modelContext = document.modelContext ?? {};
  modelContext.registerTool = registerToolOfModelContext;
  if (!document.modelContext) {
    Object.defineProperty(document, "modelContext", { value: modelContext, configurable: true });
  }
  const toolManager = window.toolManager ?? {};
  toolManager.registerTool = registerToolOfToolManager;
  if (!window.toolManager) {
    Object.defineProperty(window, "toolManager", { value: toolManager, configurable: true });
  }

  // Only tools that say what they do, and what they take, are offered.
  const listTools = () => JSON.stringify([...toolsByName.values()]
    .filter((tool) => typeof tool.description === "string" && tool.description.trim() !== ""
      && typeof tool.inputSchema === "object" && tool.inputSchema !== null)
    .map(({ name, title, description, inputSchema, annotations }) => ({
      name,
      title: typeof title === "string" ? title : undefined,
      description,
      inputSchema,
      annotations: typeof annotations === "object" && annotations !== null ? annotations : undefined,
    })));

  /** Resolves to JSON text: { result } with the result as JSON text, or { problem }. */
  const callTool = async (name, argumentsAsText, longestWaitInMilliseconds) => {
    const tool = toolsByName.get(name);
    if (!tool) return JSON.stringify({ problem: `The page has no tool named ${name}.` });
    const stop = new AbortController();
    let timer;
    const tooLate = new Promise((resolve) => {
      timer = setTimeout(() => {
        stop.abort();
        resolve({ problem: `The tool ${name} took longer than ${longestWaitInMilliseconds / 1000} seconds.` });
      }, longestWaitInMilliseconds);
    });
    const done = (async () => {
      try {
        const result = await tool.execute(JSON.parse(argumentsAsText), { signal: stop.signal });
        return { result: result === undefined ? "null" : JSON.stringify(result) };
      } catch (error) {
        return { problem: `The tool ${name} failed: ${error?.message ?? String(error)}` };
      }
    })();
    const answer = await Promise.race([done, tooLate]);
    clearTimeout(timer);
    return JSON.stringify(answer);
  };

  Object.defineProperty(globalThis, NAME_OF_THE_WAY_IN, {
    value: Object.freeze({ listTools, callTool }),
    enumerable: false,
    configurable: false,
    writable: false,
  });
})();
