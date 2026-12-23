import { div } from "gpui-kit";
import { h_flex, Popover, v_flex } from "gpui-base";
import { getTheme } from "core/theme";
import { Icon } from "core/ui";

/** Small enough for a low address box, such as that of the Windows 98 template. */
const SIDE_OF_BUTTON = 22;
const SIDE_OF_LOCK = 18;
const SIDE_OF_CROSS = 9;
/** From the left and the top of the lock. */
const PLACE_OF_CROSS = 9.5;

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
  return "This website doesn't use encryption.";
}

/**
 * A red lock with a small cross at its corner, for beside an address. A click says “Insecure” and why, and
 * shows the certificate if there is one. It is there only if something is wrong, so put it in
 * `.children()`:
 *
 * `.children(renderConnectionProblem("connection-problem", getTabInFront()))`
 *
 * @param {string} id Another one for each in this mod.
 * @param {{ url: string, certificate?: import("core/tabs").Certificate | null } | null} tab
 * @param {{ background?: import("core/theme").Color }} [look] The colour behind it, if that isn't
 *   the theme's `background`. The corner of the lock is cut out with it.
 */
export function renderConnectionProblem(id, tab, { background = getTheme().background } = {}) {
  const problem = describeConnectionProblem(tab);
  if (problem === null) return [];
  const keepPress = (event, cx) => cx.stop_propagation();
  // An address is often in something that hears clicks too, such as a tab that can be dragged. It
  // still hears the button go up, or a drag that ends here would never end.
  return [div().id(`around-${id}`).flex_none().cursor_default()
    .on_mouse_down("left", keepPress).on_click(keepPress)
    .child(Popover.new(id).anchor("top_left")
      .trigger(renderLockWithCross(`${id}-button`, background))
      .content(renderDetails(problem, tab.certificate ?? null)))];
}

/** Lucide has no such lock, so this is its lock with its × over a corner that is cut out. */
function renderLockWithCross(id, background) {
  const theme = getTheme();
  return h_flex().id(id).group(id).role("button").accessibility_label("Insecure").tooltip("Insecure")
    .size(SIDE_OF_BUTTON).items_center().justify_center().rounded(6)
    .hover((button) => button.bg(theme.accent))
    .child(div().relative().size(SIDE_OF_LOCK)
      .child(Icon.new("lock").size(SIDE_OF_LOCK).text_color(theme.destructive))
      .child(div().absolute().top(PLACE_OF_CROSS).left(PLACE_OF_CROSS).p(0.5).rounded(SIDE_OF_CROSS)
        .bg(background).group_hover(id, (corner) => corner.bg(theme.accent))
        .child(Icon.new("x").size(SIDE_OF_CROSS).text_color(theme.destructive))));
}

function renderDetails(problem, certificate) {
  const theme = getTheme();
  const lines = certificate === null ? [] : listDetails(certificate);
  return v_flex().w(300).mt(10).p(14).gap(6).rounded(12).bg(theme.background)
    .text_size(13).text_color(theme.foreground)
    .border_1().border_color(theme.border).shadow_lg()
    // What is behind it would hear of it too.
    .on_mouse_down("left", (event, cx) => cx.stop_propagation())
    .child(div().font_semibold().text_color(theme.destructive).child("Insecure"))
    .child(div().whitespace_normal().child(problem))
    .child(div().whitespace_normal().text_color(theme.muted_foreground)
      .child("Others could read or change what you send and see, so don't type passwords or credit cards here."))
    .when(lines.length > 0, (card) => card.child(
      v_flex().mt(6).pt(12).gap(6).border_t_1().border_color(theme.border)
        .children(lines.map(([name, text]) => h_flex().items_start().gap(10)
          .child(div().flex_none().w(64).text_color(theme.muted_foreground).child(name))
          .child(div().flex_1().min_w_0().whitespace_normal().child(text))))));
}

/** What the certificate says, without what it leaves out. @param {import("core/tabs").Certificate} certificate */
function listDetails({ problem, issuedTo, issuedBy, websites, validFrom, validUntil }) {
  return [
    ["Issued to", issuedTo],
    // Only then does it say more than the line above.
    ["Websites", problem === "wrongWebsite" ? websites.slice(0, 5).join(", ") : ""],
    ["Issued by", issuedBy],
    ["Valid", describePeriod(validFrom, validUntil)],
  ].filter(([, text]) => text !== "");
}

/** Nothing if it doesn't say. @param {number | null} from @param {number | null} until */
function describePeriod(from, until) {
  if (from !== null && until !== null) return `${formatDate(from)} – ${formatDate(until)}`;
  if (from !== null) return `from ${formatDate(from)}`;
  return until === null ? "" : `until ${formatDate(until)}`;
}

/** Such as “Apr 12 2015”. @param {number} time */
function formatDate(time) {
  return new Date(time).toDateString().slice(4);
}
