// The agents and example requests of the page, and the texts that it copies. `main.js` decides how it looks.

/**
 * @typedef {object} Agent
 * @property {string} id
 * @property {string} name
 * @property {string} startsWith The command that opens it in the folder where Terminal is.
 * @property {string} documentation Where its makers explain how to install it.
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
    documentation: "https://code.claude.com/docs/en/quickstart",
  },
  {
    id: "codex",
    name: "Codex",
    startsWith: "codex",
    documentation: "https://learn.chatgpt.com/docs/codex/cli",
  },
  {
    id: "grok-build",
    name: "Grok Build",
    startsWith: "grok",
    documentation: "https://docs.grok.com/build/overview",
  },
  {
    id: "opencode",
    name: "OpenCode",
    startsWith: "opencode",
    documentation: "https://opencode.ai/docs",
  },
];

/** @type {readonly { icon: string, request: string }[]} */
export const EXAMPLE_REQUESTS = [
  { icon: "palette", request: "Give my browser a warm, dark theme" },
  { icon: "panel-right", request: "Move my tabs to the right" },
  { icon: "eye-off", request: "Hide Shorts on YouTube" },
  { icon: "a-large-small", request: "Make Wikipedia's text larger" },
  { icon: "notebook-pen", request: "Add a panel for notes" },
  { icon: "bookmark", request: "Add bookmarks" },
  { icon: "panel-left-close", request: "Hide my tabs until I need them" },
  { icon: "undo-2", request: "Undo your last change" },
];

const NOTE_FOR_AI_CHATS =
  "Open my change-browse config folder and start my AI agent, ready to build my ideal browser. Agents, see AGENTS.md in the config folder";

/**
 * Opens the agent in the setup folder, when it is pasted in Terminal. The first line does nothing
 * there. It is for an AI chat, if someone pastes it in one, so that it knows what this is for.
 * It isn't a comment with `#`, because zsh would give that to the agent when it is pasted.
 * @param {Agent} agent
 * @param {string} setupFolder
 */
export function writeCommandToOpen(agent, setupFolder) {
  return `: ${quoteForTerminal(NOTE_FOR_AI_CHATS)}\ncd ${quoteForTerminal(setupFolder)} && ${agent.startsWith}`;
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
