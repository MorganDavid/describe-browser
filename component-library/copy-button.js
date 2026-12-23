import { Button, IconButton } from "core/ui";

const MILLISECONDS_THAT_IT_SAYS_COPIED = 1500;

/** The latest click on each button that says “Copied” now, by the ID of the button. */
const latestClicks = new Map();

/**
 * Copies text, and then says so for a moment. Cmd+V pastes it anywhere:
 *
 * `renderCopyButton("copy-address", tab.url)`
 *
 * It is a small icon. With a label, it is a button with words, and then its width can change
 * unless you set it: `renderCopyButton("copy-address", tab.url, { label: "Copy address" }).w(140)`.
 *
 * @param {string} id Another one for each copy button in this mod.
 * @param {string} text Exactly what is copied.
 * @param {{ label?: string }} [look]
 */
export function renderCopyButton(id, text, { label } = {}) {
  const wasJustCopied = latestClicks.has(id);
  const icon = wasJustCopied ? "check" : "copy";
  const button = label === undefined
    ? IconButton.new(id, icon).small().tooltip(wasJustCopied ? "Copied" : "Copy")
    : Button.new(id).icon(icon).label(wasJustCopied ? "Copied" : label);
  return button.on_click((event, cx) => {
    cx.write_to_clipboard(text);
    const thisClick = {};
    latestClicks.set(id, thisClick);
    cx.notify();
    cx.spawn(async (cx) => {
      await cx.sleep(MILLISECONDS_THAT_IT_SAYS_COPIED);
      // A later click shows it for longer.
      if (latestClicks.get(id) !== thisClick) return;
      latestClicks.delete(id);
      cx.notify();
    });
  });
}
