// Everything on the page that can be copied. `main.js` decides how it looks.

/**
 * @typedef {object} Agent
 * @property {string} id
 * @property {string} name
 * @property {string} startsWith The command that opens it in the folder where Terminal is.
 * @property {string} installCommand The one for macOS, from its official documentation.
 * @property {string} needs What you must have to use it.
 */

/**
 * Each of them reads the instructions in the setup folder by itself: Claude Code reads
 * `CLAUDE.md`, and the others read `AGENTS.md`.
 * @type {readonly Agent[]}
 */
export const AGENTS = [
  {
    id: "claude-code",
    name: "Claude Code",
    startsWith: "claude",
    installCommand: "curl -fsSL https://claude.ai/install.sh | bash",
    needs: "Needs a paid Claude plan or a Claude Console account.",
  },
  {
    id: "codex",
    name: "Codex",
    startsWith: "codex",
    installCommand: "curl -fsSL https://chatgpt.com/codex/install.sh | sh",
    needs: "Asks you to sign in with ChatGPT the first time.",
  },
  {
    id: "grok-build",
    name: "Grok Build",
    startsWith: "grok",
    installCommand: "curl -fsSL https://x.ai/cli/unified/install.sh | bash",
    needs: "Cursor is now part of it. Asks you to sign in the first time.",
  },
  {
    id: "opencode",
    name: "OpenCode",
    startsWith: "opencode",
    installCommand: "curl -fsSL https://opencode.ai/v2/install | bash",
    needs: "Works with many AI providers. Type /connect in it to choose one.",
  },
];

/** @type {readonly { title: string, icon: string, requests: readonly string[] }[]} */
export const EXAMPLE_REQUESTS = [
  {
    title: "Looks",
    icon: "palette",
    requests: ["Give my browser a warm, dark theme", "Make the text in the tab list bigger"],
  },
  {
    title: "Layout",
    icon: "panel-left",
    requests: ["Move my tabs to the right", "Hide the tabs until my mouse is at the edge"],
  },
  {
    title: "New things",
    icon: "sparkles",
    requests: ["Add a panel for notes", "Add bookmarks, with a key to save the page I'm on"],
  },
  {
    title: "Websites",
    icon: "globe",
    requests: ["Hide Shorts on YouTube", "Make Wikipedia's text larger"],
  },
];

export const REQUEST_TO_UNDO = "Undo your last change to my browser";

/**
 * Opens the agent in the setup folder, when it is pasted in Terminal.
 * @param {Agent} agent
 * @param {string} setupFolder
 */
export function writeCommandToOpen(agent, setupFolder) {
  return `cd ${quoteForTerminal(setupFolder)} && ${agent.startsWith}`;
}

/**
 * For an agent that doesn't find the instructions by itself, or isn't in Terminal.
 * @param {string} setupFolder
 */
export function writeMessageForAnyAgent(setupFolder) {
  return `Read AGENTS.md in ${setupFolder}, then help me change my browser.`;
}

/**
 * A folder may have spaces and quotes in its name.
 * @param {string} text
 */
function quoteForTerminal(text) {
  return `'${text.replaceAll("'", "'\\''")}'`;
}
