// How to change this browser with an AI agent, in a tab at `mod://how-to-modify-browser`.
// What there is to copy, and the list of agents, are in `what-to-copy.js`.

import { View, div, svg } from "gpui-kit";
import { Button as PlainButton, Radio, RadioGroup, h_flex, v_flex } from "gpui-base";
import { renderCopyButton } from "core/component-library";
import { showFileInFinder } from "core/downloads";
import { getSetupFolderPath } from "core/setup-folder";
import { openTab } from "core/tabs";
import { getTheme } from "core/theme";
import {
  AGENTS, EXAMPLE_REQUESTS, writeCommandToOpen, writeMessageForAnyAgent,
} from "./what-to-copy.js";

const ANOTHER_AGENT = { id: "another-agent", name: "Another agent" };
const FONT_OF_COMMANDS = "Menlo";
const MILLISECONDS_THAT_IT_SAYS_COPIED = 1500;
/** Enough for “Copied”, so that the button stays as wide as it is. */
const WIDTH_OF_COPY_BUTTON = 108;
/** Of the circle with the number of a step. */
const WIDTH_OF_MARK = 24;
/** From the edge of a box to its icon. */
const PADDING_OF_BOX = 16;
const PADDING_OF_QUIET_BUTTON = 10;
const ICON_SIZE = 16;
const GAP_AFTER_ICON = 10;

export default class HowToModifyBrowser extends View {
  init() {
    this.chosenAgentId = AGENTS[0].id;
    /** The request that says it was copied now. @type {{ request: string } | null} */
    this.latestCopy = null;
    this.problemWithFinder = "";
  }

  render() {
    const theme = getTheme();
    return v_flex().id("how-to-modify-browser").size_full().overflow_y_scroll()
      .bg(theme.surface).text_color(theme.surface_foreground)
      .child(h_flex().flex_none().w_full().justify_center().px(24).pt(48).pb(72)
        .child(v_flex().w_full().max_w(680).gap(48)
          .child(this.renderIntroduction())
          .child(this.renderHowToOpenAgent())
          .child(this.renderWhatToAskFor())));
  }

  renderIntroduction() {
    const theme = getTheme();
    return v_flex().flex_none().gap(10)
      .child(div().whitespace_normal().text_size(26).line_height(1.25).font_semibold()
        .child("This browser has no settings menu"))
      .child(div().whitespace_normal().text_size(15).line_height("24px")
        .text_color(theme.muted_foreground)
        .child("Change-browse has no settings menus, because nearly everything you see is a mod (short for modification) that your AI agent can replace. Tabs, address bar, history, downloads. It's all modifiable, just how you want it."))
      .child(this.renderWhatIsOffLimits());
  }

  /** Filled, unlike the boxes that can be clicked or copied. */
  renderWhatIsOffLimits() {
    const theme = getTheme();
    return h_flex().flex_none().items_start().gap(GAP_AFTER_ICON).mt(14).p(PADDING_OF_BOX).rounded(14)
      .border_1().border_color(theme.secondary)
      .bg(theme.secondary).text_color(theme.secondary_foreground)
      // As high as the first line of the text, so that the lock is at its middle.
      .child(h_flex().flex_none().h(22).items_center()
        .child(svg("icons/lock.svg").flex_none().size(ICON_SIZE).text_color(theme.secondary_foreground)))
      .child(v_flex().flex_1().min_w_0().gap(2).text_size(14).line_height("22px")
        .child(div().whitespace_normal().font_semibold().child("Core browser code is off limits"))
        .child(div().whitespace_normal()
          .child("AI-made modifications (mods) can change UI or websites, but never the browser's core.")));
  }

  renderHowToOpenAgent() {
    const agent = AGENTS.find(({ id }) => id === this.chosenAgentId);
    const setupFolder = getSetupFolderPath();
    return this.renderStep(1, "Open an agent, it'll know what to do")
      .child(this.renderAgentChoice())
      .child(agent
        ? this.renderTextToPaste({
          icon: "square-terminal",
          where: "Paste in Terminal",
          copyButtonId: `copy-command-${agent.id}`,
          text: writeCommandToOpen(agent, setupFolder),
          font: FONT_OF_COMMANDS,
        })
        : this.renderTextToPaste({
          icon: "message-square",
          where: "Paste in your agent",
          copyButtonId: "copy-message",
          text: writeMessageForAnyAgent(setupFolder),
        }))
      // Closer to the box that it belongs to, with the first icon below the one in the box.
      .child(h_flex().flex_none().flex_wrap().gap(4).mt(-8).pl(PADDING_OF_BOX - PADDING_OF_QUIET_BUTTON)
        .child(this.renderQuietButton("show-in-finder", "folder-open", "Show in Finder",
          (event, cx) => this.showInFinder(setupFolder, cx)))
        .children(agent ? [this.renderLinkToDocumentation(agent)] : []))
      .when(this.problemWithFinder !== "", (step) => step.child(
        div().whitespace_normal().text_size(14).text_color(getTheme().destructive)
          .child(this.problemWithFinder)));
  }

  renderAgentChoice() {
    const choices = [...AGENTS, ANOTHER_AGENT];
    return RadioGroup.new("agents").axis("horizontal")
      .flex().flex_wrap().gap(8)
      .children(choices.map(({ id, name }, index) =>
        this.renderAgentOption(id, name).set_position(index + 1, choices.length)));
  }

  renderAgentOption(id, name) {
    const theme = getTheme();
    const isChosen = id === this.chosenAgentId;
    return Radio.new(`agent-${id}`).checked(isChosen).accessibility_label(name)
      .flex().flex_none().items_center().gap(8).h(36).pl(11).pr(14).rounded(10)
      .border_1().border_color(isChosen ? theme.input : theme.border)
      .when(isChosen, (option) => option.bg(theme.background).text_color(theme.foreground))
      .when(!isChosen, (option) => option.cursor_pointer().hover((hovered) => hovered.bg(theme.accent)))
      .focus((focused) => focused.border_color(theme.ring))
      .on_change((_, cx) => {
        this.chosenAgentId = id;
        cx.notify();
      })
      .child(h_flex().flex_none().size(14).justify_center().rounded_full()
        .border_1().border_color(isChosen ? theme.primary : theme.muted_foreground)
        .when(isChosen, (circle) => circle.child(div().size(8).rounded_full().bg(theme.primary))))
      .child(div().text_size(14).child(name));
  }

  /** The whole text, however long it is, with the one bright button of the page. */
  renderTextToPaste({ icon, where, copyButtonId, text, font = "" }) {
    const theme = getTheme();
    // With a label, it is always a `Button`, which can be `primary()`.
    const copyButton = /** @type {import("core/ui").ButtonElement} */ (
      renderCopyButton(copyButtonId, text, { label: "Copy" }));
    return this.renderBox()
      .child(h_flex().flex_none().gap(GAP_AFTER_ICON).pl(PADDING_OF_BOX).pr(8).py(8).border_b_1().border_color(theme.border)
        .child(svg(`icons/${icon}.svg`).flex_none().size(ICON_SIZE).text_color(theme.muted_foreground))
        .child(div().flex_1().min_w_0().text_size(13).text_color(theme.muted_foreground).child(where))
        .child(copyButton.primary().min_w(WIDTH_OF_COPY_BUTTON)))
      .child(div().p(PADDING_OF_BOX).whitespace_normal().text_size(14).line_height("22px")
        .when(font !== "", (shown) => shown.font_family(font))
        .children(text.split("\n").map((line) => div()
          // A note, which does nothing in Terminal.
          .when(line.startsWith(": "), (note) => note.text_color(theme.muted_foreground))
          .child(line))));
  }

  renderLinkToDocumentation({ id, name, documentation }) {
    return this.renderQuietButton(`documentation-${id}`, "arrow-up-right", `${name} docs`,
      () => openTab(documentation));
  }

  renderQuietButton(id, icon, label, onClick) {
    const theme = getTheme();
    return PlainButton.new(id).accessibility_label(label)
      .flex_none().items_center().gap(GAP_AFTER_ICON).h(32).px(PADDING_OF_QUIET_BUTTON).rounded(8)
      .border_1().border_color(theme.surface).text_color(theme.muted_foreground)
      .cursor_pointer()
      .hover((button) => button.bg(theme.accent))
      .focus((button) => button.border_color(theme.ring))
      .on_click(onClick)
      .child(svg(`icons/${icon}.svg`).flex_none().size(ICON_SIZE).text_color(theme.muted_foreground))
      .child(div().text_size(13).child(label));
  }

  renderWhatToAskFor() {
    return this.renderStep(2, "Ask for a change")
      // Two beside each other, or one if there is no room.
      .child(div().flex().flex_wrap().items_stretch().gap(8)
        .children(EXAMPLE_REQUESTS.map((example) => this.renderRequest(example))));
  }

  /** All of it copies the request. */
  renderRequest({ icon, request }) {
    const theme = getTheme();
    const wasJustCopied = this.latestCopy?.request === request;
    return PlainButton.new(`copy-request-${request}`)
      .accessibility_label(wasJustCopied ? `Copied: ${request}` : `Copy: ${request}`)
      .flex_1().min_w(280).items_center().justify_start().min_h(48).gap(GAP_AFTER_ICON).px(PADDING_OF_BOX).py(10).rounded(12)
      .border_1().border_color(theme.border).bg(theme.background).text_color(theme.foreground)
      .cursor_pointer()
      .hover((row) => row.bg(theme.accent))
      .focus((row) => row.border_color(theme.ring))
      .on_click((event, cx) => this.copyRequest(request, cx))
      .child(svg(`icons/${icon}.svg`).flex_none().size(ICON_SIZE).text_color(theme.muted_foreground))
      .child(div().flex_1().min_w_0().whitespace_normal().text_size(14).line_height(1.4).child(request))
      .child(svg(wasJustCopied ? "icons/check.svg" : "icons/copy.svg").flex_none().size(ICON_SIZE)
        .text_color(wasJustCopied ? theme.primary : theme.muted_foreground));
  }

  /** @param {number} number @param {string} title */
  renderStep(number, title) {
    const theme = getTheme();
    return v_flex().flex_none().gap(16)
      .child(h_flex().flex_none().gap(GAP_AFTER_ICON)
        .child(h_flex().flex_none().size(WIDTH_OF_MARK).justify_center().rounded_full().bg(theme.secondary)
          .text_size(13).line_height(1).font_semibold().text_color(theme.secondary_foreground)
          .child(String(number)))
        .child(div().flex_1().min_w_0().text_size(18).line_height(1.35).font_semibold().child(title)));
  }

  renderBox() {
    const theme = getTheme();
    return v_flex().flex_none().rounded(14).border_1().border_color(theme.border)
      .bg(theme.background).text_color(theme.foreground);
  }

  showInFinder(setupFolder, cx) {
    try {
      showFileInFinder(setupFolder);
      this.problemWithFinder = "";
    } catch (error) {
      this.problemWithFinder = `Could not show the folder: ${error.message}`;
    }
    cx.notify();
  }

  copyRequest(request, cx) {
    cx.write_to_clipboard(request);
    const thisCopy = { request };
    this.latestCopy = thisCopy;
    cx.notify();
    cx.spawn(async (cx) => {
      await cx.sleep(MILLISECONDS_THAT_IT_SAYS_COPIED);
      // A later click shows it for longer.
      if (this.latestCopy !== thisCopy) return;
      this.latestCopy = null;
      cx.notify();
    });
  }
}
