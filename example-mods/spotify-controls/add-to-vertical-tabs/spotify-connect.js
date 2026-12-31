// Signs in to Spotify and out again, for the data mod `spotify-remote`. Until you have signed in,
// there is a button with a note beside the downloads, which opens a box to do that. Afterwards, a
// right-click on the small player opens the box, to sign out.

import { div } from "gpui-kit";
import { h_flex, v_flex } from "gpui-base";
import { runAction } from "core/actions";
import { renderCopyButton } from "core/component-library";
import { readFromDataMod } from "core/data";
import { getTheme } from "core/theme";
import { Button, IconButton, TextField, TextFieldState } from "core/ui";

const keepPress = (_event, cx) => cx.stop_propagation();

/** Make one in `init()` and keep it. */
export class SpotifyConnect {
  constructor() {
    this.isBoxOpen = false;
    this.problem = "";
    this.clientId = TextFieldState.new("Client ID");
    /** The one used last, as of the last time this was drawn: a click can't read it. */
    this.savedClientId = "";
  }

  /** Only until you have signed in. */
  renderButton() {
    const { data } = readFromDataMod("spotify-remote", "account");
    if (!data) return div();
    this.savedClientId = data.clientId;
    if (data.isSignedIn) return div();
    return div().flex_none().on_mouse_down("left", keepPress)
      .child(IconButton.new("spotify-connect", "music").small().tooltip("Connect Spotify")
        .on_click((event, cx) => this.showOrHideBox(cx)));
  }

  /** The box, or only what went wrong, or nothing. */
  renderBox() {
    const theme = getTheme();
    const { data, error } = readFromDataMod("spotify-remote", "account");
    const problem = this.problem || data?.signInProblem || error || "";
    const isBoxOpen = this.isBoxOpen && Boolean(data);
    return v_flex().id("above-spotify").flex_none().gap(8)
      .when(isBoxOpen || problem !== "", (above) => above.px(12).py(8))
      .when(isBoxOpen, (above) => above.on_mouse_down("left", keepPress)
        .child(data.isSignedIn ? this.renderSignOut() : this.renderSignIn(data)))
      .when(problem !== "", (above) => above.child(
        div().whitespace_normal().text_size(12).text_color(theme.destructive).child(problem)));
  }

  renderSignIn({ redirectUri }) {
    const theme = getTheme();
    const step = (text) => div().whitespace_normal().text_size(12).text_color(theme.muted_foreground).child(text);
    return v_flex().gap(8).p(10).rounded(10).bg(theme.background).border_1().border_color(theme.border)
      .child("Connect Spotify")
      .child(step("1. At developer.spotify.com/dashboard, create an app with this Redirect URI:"))
      .child(h_flex().gap(4).items_center()
        .child(div().flex_1().min_w_0().truncate().text_size(12).child(redirectUri))
        .child(renderCopyButton("copy-spotify-redirect", redirectUri)))
      .child(step("2. Paste the app's Client ID here:"))
      .child(TextField.new(this.clientId))
      .child(Button.new("spotify-sign-in").primary().label("Sign in to Spotify")
        .on_click((event, cx) => this.run(cx, async () => {
          await runAction("spotify-remote.startSignIn", { clientId: this.clientId.value() });
          this.isBoxOpen = false;
        })));
  }

  renderSignOut() {
    return Button.new("spotify-sign-out").label("Sign out of Spotify")
      .on_click((event, cx) => this.run(cx, async () => {
        await runAction("spotify-remote.signOut");
        this.isBoxOpen = false;
      }));
  }

  showOrHideBox(cx) {
    this.isBoxOpen = !this.isBoxOpen;
    this.problem = "";
    if (this.isBoxOpen && this.clientId.value() === "") {
      this.clientId.set_value(this.savedClientId);
    }
    cx.notify();
  }

  /** Runs an action, and shows why if it fails. */
  run(cx, act) {
    cx.spawn(async (cx) => {
      try {
        await act();
        this.problem = "";
      } catch (error) {
        this.problem = error.message;
      }
      cx.notify();
    });
  }
}
