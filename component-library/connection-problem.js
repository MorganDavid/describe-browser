import { div } from "gpui-kit";
import { h_flex, Popover, v_flex } from "gpui-base";
import { getTheme } from "core/theme";
import { Icon } from "core/ui";

/** Why the certificate of a website can't be trusted, in words. */
const CERTIFICATE_PROBLEMS = {
  expired: "The certificate of this website has expired.",
  notYetValid: "The certificate of this website isn't valid yet.",
  wrongWebsite: "The certificate is for another website.",
  notTrusted: "Nobody that your Mac trusts vouches for the certificate of this website.",
  revoked: "The certificate of this website was taken back.",
  other: "The certificate of this website breaks a rule that your Mac checks.",
};

/**
 * Why others may read or change what you and this website send, in words. `null` if nothing is
 * wrong, or if it isn't known yet.
 *
 * @param {{ url: string, certificate?: import("core/tabs").Certificate | null } | null} tab
 */
export function describeConnectionProblem(tab) {
  if (!tab) return null;
  if (tab.certificate?.problem) return CERTIFICATE_PROBLEMS[tab.certificate.problem];
  const host = /^http:\/\/(?:[^/?#@]*@)?(\[[^\]]*\]|[^/?#:]*)/i.exec(tab.url)?.[1];
  // Nothing leaves this computer.
  if (host === undefined || /^(localhost|.+\.localhost|127(\.\d+){3}|\[::1\])$/i.test(host)) return null;
  return "This website doesn't encrypt what you send and see.";
}

/**
 * “Not secure”, for beside an address. A click shows why, and the certificate if there is one.
 * It is there only if something is wrong, so put it in `.children()`:
 *
 * `.children(renderConnectionProblem("connection-problem", getTabInFront()))`
 *
 * @param {string} id Another one for each in this mod.
 * @param {{ url: string, certificate?: import("core/tabs").Certificate | null } | null} tab
 */
export function renderConnectionProblem(id, tab) {
  const problem = describeConnectionProblem(tab);
  if (problem === null) return [];
  const theme = getTheme();
  const keepPress = (event, cx) => cx.stop_propagation();
  // An address is often in something that hears presses too, such as a tab that can be dragged.
  return [div().id(`around-${id}`).flex_none().cursor_default()
    .on_mouse_down("left", keepPress).on_mouse_up("left", keepPress).on_click(keepPress)
    .child(Popover.new(id).anchor("top_left")
      .trigger(h_flex().id(`${id}-button`).role("button").items_center().gap(4).px(6).h(20).rounded(6)
        .text_size(12).text_color(theme.destructive).hover((it) => it.bg(theme.accent))
        .child(Icon.new("triangle-alert").size(12)).child("Not secure"))
      .content(renderDetails(problem, tab.certificate ?? null)))];
}

function renderDetails(problem, certificate) {
  const theme = getTheme();
  const lines = certificate === null ? [] : [
    ["Issued to", certificate.issuedTo],
    ["Issued by", certificate.issuedBy],
    ["Valid from", formatDate(certificate.validFrom)],
    ["Valid until", formatDate(certificate.validUntil)],
    ["Websites", certificate.websites.slice(0, 5).join(", ")],
  ].filter(([, text]) => text !== "");
  return v_flex().w(320).p(12).gap(8).rounded(12).bg(theme.background).text_size(13)
    .border_1().border_color(theme.border).shadow_lg()
    .on_mouse_down("left", (event, cx) => cx.stop_propagation())
    .child(div().whitespace_normal().child(problem))
    .child(div().whitespace_normal().text_color(theme.muted_foreground)
      .child("Don't type passwords or credit cards here."))
    .children(lines.map(([name, text]) => h_flex().items_start().gap(8)
      .child(div().flex_none().w(76).text_color(theme.muted_foreground).child(name))
      .child(div().flex_1().min_w_0().whitespace_normal().child(text))));
}

/** @param {number | null} time */
function formatDate(time) {
  return time === null ? "" : new Date(time).toDateString();
}
