// The look of Windows 98: grey boxes with raised and sunken edges, and blue title bars. Every mod
// that uses it has the same copy, because a mod can't import from another. All colours are from
// the theme: `background` is the lit edge, `border` and `foreground` are the dark ones.

import { Background, div, svg } from "gpui-kit";
import { h_flex } from "gpui-base";
import { getTheme } from "core/theme";

const edge = (x, y, color) => ({ x, y, color, inset: true });

/** Stands out, such as a button. The first edge is drawn over the next ones. */
export function raised() {
  const { background, border, foreground } = getTheme();
  return [edge(-1, -1, foreground), edge(1, 1, background), edge(-2, -2, border)];
}

/** Lies deeper, such as a text field or a pressed button. */
export function sunken() {
  const { background, border, foreground, muted } = getTheme();
  return [edge(-1, -1, background), edge(1, 1, border), edge(-2, -2, muted), edge(2, 2, foreground)];
}

/** A tab, which is open at the bottom. */
export function raisedTab() {
  const { background, border, foreground } = getTheme();
  return [edge(-1, 0, foreground), edge(1, 1, background), edge(-2, 0, border)];
}

/** Raised edges around an `IconButton`, or anything that has one in it. They sink while you press it. */
export function renderRaisedButton(id, button) {
  return div().id(`raised-${id}`).flex_none().p(2).bg(getTheme().surface).shadow(raised())
    .active((frame) => frame.shadow(sunken()))
    .child(button);
}

/** The small × of a title bar or tab. */
export function renderSmallCloseButton(id, tooltip, close) {
  const theme = getTheme();
  return h_flex().id(id).role("button").flex_none().w(16).h(14).items_center().justify_center()
    .bg(theme.surface).shadow(raised()).active((button) => button.shadow(sunken()))
    .tooltip(tooltip)
    // What is behind it would hear of it too.
    .on_mouse_down("left", (event, cx) => cx.stop_propagation())
    .on_click((event, cx) => {
      cx.stop_propagation();
      close();
    })
    .child(svg("icons/x.svg").size(10).text_color(theme.foreground));
}

/** From dark to light blue. */
export function titleBarColors() {
  const { primary, ring } = getTheme();
  return Background.linear_gradient(90, primary, ring);
}

/** The top of a box over the page. */
export function renderTitleBar(title, close) {
  return h_flex().flex_none().h(22).pl(6).pr(4).gap(6).items_center().bg(titleBarColors())
    .text_color(getTheme().primary_foreground)
    .child(div().flex_1().min_w_0().truncate().font_bold().child(title))
    .child(renderSmallCloseButton("close-box", "Close", close));
}

/** Lies only a little deeper, such as a part of the status bar. */
export function slightlySunken() {
  const { background, border } = getTheme();
  return [edge(-1, -1, background), edge(1, 1, border)];
}

/** Stands out only a little, such as a button of the toolbar under the mouse. */
export function slightlyRaised() {
  const { background, border } = getTheme();
  return [edge(-1, -1, border), edge(1, 1, background)];
}
