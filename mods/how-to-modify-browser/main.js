// How to change this browser with an AI agent, in a tab at `mod://how-to-modify-browser`.
// What there is to copy, and the list of agents, are in `what-to-copy.js`.

import { View, div, svg } from "gpui-kit";
import { Button as PlainButton, Radio, RadioGroup, h_flex, v_flex } from "gpui-base";
import { renderCopyButton } from "core/component-library";
import { showFileInFinder } from "core/downloads";
import { getSetupFolderPath } from "core/setup-folder";
import { getTheme } from "core/theme";
import { Button } from "core/ui";
import {
  AGENTS, EXAMPLE_REQUESTS, REQUEST_TO_UNDO, writeCommandToOpen, writeMessageForAnyAgent,
} from "./what-to-copy.js";

const ANOTHER_AGENT = { id: "another-agent", name: "Another agent" };
const FONT_OF_COMMANDS = "Menlo";
const MILLISECONDS_THAT_IT_SAYS_COPIED = 1500;
/** Enough for “Copied”, so that the button stays as wide as it is. */
const WIDTH_OF_COPY_BUTTON = 108;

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
        .child(v_flex().w_full().max_w(680).gap(44)
          .child(this.renderTitle())
          .child(this.renderSetupFolder())
          .child(this.renderHowToOpenAgent())
          .child(this.renderWhatToAskFor())
          .child(this.renderWhatToDoIfItGoesWrong())));
  }

  renderTitle() {
    return v_flex().flex_none().gap(8)
      .child(div().text_size(26).line_height(1.25).font_semibold().child("Make this browser yours"))
      .child(this.renderExplanation(
        "You describe a change, an AI agent makes it, and the window updates by itself.")
        .text_size(15));
  }

  renderSetupFolder() {
    const setupFolder = getSetupFolderPath();
    return this.renderStep(1, "Find your setup folder")
      .child(this.renderExplanation(
        "The files in this folder decide how your browser looks and works. The agent changes them for you."))
      .child(this.renderTextWithButtons(setupFolder, [
        this.renderWideCopyButton("copy-setup-folder", setupFolder),
        Button.new("show-in-finder").label("Show in Finder")
          .on_click((event, cx) => this.showInFinder(setupFolder, cx)),
      ], { font: FONT_OF_COMMANDS }))
      .when(this.problemWithFinder !== "", (step) => step.child(
        div().whitespace_normal().text_size(14).text_color(getTheme().destructive)
          .child(this.problemWithFinder)));
  }

  renderHowToOpenAgent() {
    const agent = AGENTS.find(({ id }) => id === this.chosenAgentId);
    return this.renderStep(2, "Open an AI agent there")
      .child(this.renderExplanation(
        "An agent is a program that does what you ask. Choose the one you use, or one to try."))
      .child(this.renderAgentChoice())
      .child(agent ? this.renderCommands(agent) : this.renderMessageForAnotherAgent());
  }

  renderAgentChoice() {
    const choices = [...AGENTS, ANOTHER_AGENT];
    return RadioGroup.new("agents").axis("horizontal")
      .flex().flex_wrap().gap(8).pb(4)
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

  renderCommands(agent) {
    const command = writeCommandToOpen(agent, getSetupFolderPath());
    return v_flex().flex_none().gap(12)
      .child(this.renderExplanation(
        "Press Cmd+Space, type Terminal and press Enter. Then paste this with Cmd+V, and press Enter:"))
      .child(this.renderTextWithButtons(command, [
        // The one bright button, because this is what everyone needs.
        this.renderWideCopyButton(`copy-command-${agent.id}`, command).primary(),
      ], { font: FONT_OF_COMMANDS }))
      .child(this.renderHowToInstall(agent));
  }

  renderHowToInstall({ id, name, needs, installCommand }) {
    const theme = getTheme();
    return v_flex().flex_none().pt(12).gap(10)
      .child(v_flex().gap(2)
        .child(div().text_size(14).line_height(1.5).font_semibold().child(`Don't have ${name} yet?`))
        .child(this.renderExplanation(`${needs} To install it, paste this in Terminal:`)))
      .child(this.renderTextWithButtons(installCommand, [
        this.renderWideCopyButton(`copy-install-command-${id}`, installCommand),
      ], { font: FONT_OF_COMMANDS }).bg(theme.surface).text_color(theme.surface_foreground))
      .child(this.renderExplanation(
        "When it's done, open a new Terminal window with Cmd+N, and paste the first command there."));
  }

  renderMessageForAnotherAgent() {
    const message = writeMessageForAnyAgent(getSetupFolderPath());
    return v_flex().flex_none().gap(12)
      .child(this.renderExplanation(
        "Any agent that can change files on this Mac will do. Paste this message to it:"))
      .child(this.renderTextWithButtons(message, [
        this.renderWideCopyButton("copy-message", message).primary(),
      ]));
  }

  renderWhatToAskFor() {
    return this.renderStep(3, "Ask for a change")
      .child(this.renderExplanation(
        "Tell the agent what you want, in your own words. Or click an example to copy it, and paste it there."))
      // Two groups beside each other, or one if there is no room.
      .child(div().flex().flex_wrap().items_stretch().pt(8).gap_x(16).gap_y(24)
        .children(EXAMPLE_REQUESTS.map((group) => this.renderGroupOfRequests(group))));
  }

  renderGroupOfRequests({ title, icon, requests }) {
    const theme = getTheme();
    return v_flex().flex_1().min_w(280).gap(8)
      .child(h_flex().flex_none().px(4).gap(7).text_color(theme.muted_foreground)
        .child(svg(`icons/${icon}.svg`).flex_none().size(14).text_color(theme.muted_foreground))
        .child(div().text_size(13).font_semibold().child(title)))
      // Each has room for two lines, so that those in boxes beside each other are level.
      .child(this.renderBox().flex_grow(1).p(6)
        .children(requests.map((request) => this.renderRequest(request).min_h(56))));
  }

  /** All of it copies the request. */
  renderRequest(request) {
    const theme = getTheme();
    const wasJustCopied = this.latestCopy?.request === request;
    return PlainButton.new(`copy-request-${request}`)
      .accessibility_label(wasJustCopied ? `Copied: ${request}` : `Copy: ${request}`)
      .flex_none().w_full().items_center().justify_start().min_h(40).gap(12).px(10).py(7).rounded(9)
      .border_1().border_color(theme.background)
      .cursor_pointer()
      .hover((row) => row.bg(theme.accent))
      .focus((row) => row.border_color(theme.ring))
      .on_click((event, cx) => this.copyRequest(request, cx))
      .child(div().flex_1().min_w_0().whitespace_normal().text_size(14).line_height(1.4).child(request))
      .child(svg(wasJustCopied ? "icons/check.svg" : "icons/copy.svg").flex_none().size(15)
        .text_color(wasJustCopied ? theme.primary : theme.muted_foreground));
  }

  renderWhatToDoIfItGoesWrong() {
    return v_flex().flex_none().pt(28).gap(12).border_t_1().border_color(getTheme().border)
      .child(div().text_size(14).line_height(1.5).font_semibold().child("If something goes wrong"))
      .child(this.renderExplanation("Ask the agent to undo it:"))
      .child(this.renderBox().p(6).child(this.renderRequest(REQUEST_TO_UNDO)))
      .child(this.renderExplanation(
        "If the window can't be used, choose Mods → Restart Without Your Mods at the top of the screen."));
  }

  /** @param {number} number @param {string} title */
  renderStep(number, title) {
    const theme = getTheme();
    return v_flex().flex_none().gap(12)
      .child(h_flex().flex_none().gap(10)
        .child(h_flex().flex_none().size(24).justify_center().rounded_full().bg(theme.secondary)
          .text_size(13).line_height(1).font_semibold().text_color(theme.secondary_foreground)
          .child(String(number)))
        .child(div().flex_1().min_w_0().text_size(18).line_height(1.35).font_semibold().child(title)));
  }

  renderExplanation(text) {
    return div().whitespace_normal().text_size(14).line_height(1.5)
      .text_color(getTheme().muted_foreground).child(text);
  }

  renderBox() {
    const theme = getTheme();
    return v_flex().flex_none().rounded(14).border_1().border_color(theme.border)
      .bg(theme.background).text_color(theme.foreground);
  }

  /**
   * The whole text, however long it is. The buttons go below it if there is no room beside it.
   * @param {string} text
   * @param {any[]} buttons
   * @param {{ font?: string }} [look] The font is only for the text, not for the buttons.
   */
  renderTextWithButtons(text, buttons, { font } = {}) {
    return this.renderBox().flex_row().flex_wrap().items_start().gap(12).py(10).pl(16).pr(10)
      // With this padding, a single line is level with the buttons, which are 32 high.
      .child(div().flex_1().min_w(240).py(6).whitespace_normal().text_size(13).line_height("20px")
        .when(font !== undefined, (shown) => shown.font_family(font))
        .child(text))
      .child(h_flex().flex_none().gap(8).children(buttons));
  }

  renderWideCopyButton(id, text) {
    // With a label, it is always a `Button`, which can be `primary()`.
    const button = /** @type {import("core/ui").ButtonElement} */ (
      renderCopyButton(id, text, { label: "Copy" }));
    return button.min_w(WIDTH_OF_COPY_BUTTON);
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
