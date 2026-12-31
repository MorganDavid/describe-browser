// A small Spotify player at the bottom of the tabs, once you have signed in. A tile and the name
// of the song that plays, a thin bar for how far it is, and buttons for the song before, play or
// pause, and the next song. The button with the list, or a click on the song, opens the queue over
// the page: the floating panel of `spotify-up-next-queue`. A right-click offers to sign out.
//
// The data mod `spotify-remote` knows what plays, so this and the queue always agree. This asks it
// to look at Spotify again when it is time.
//
// Everything that moves is a `transition()`, which GPUI runs without this file. So the songs that
// come next are there too, and only the one that plays can be seen. It draws once a second while a
// song plays, for the bar.

import { div, svg } from "gpui-kit";
import { h_flex, v_flex } from "gpui-base";
import { runAction } from "core/actions";
import { readFromDataMod } from "core/data";
import { getTheme } from "core/theme";
import { Image } from "core/ui";
import { renderCover, renderPicture } from "./spotify-looks.js";

/** @typedef {import("gpui-shell").TransitionPolicy} Motion */

const SPOTIFY_GREEN = "#1ED760";
const IMAGES = "spotify-queue";

/** How many of the next songs are there unseen, so that they can come up. */
const NEXT_SONGS_READY = 3;

/** The panel is this much narrower than its tabs at each side, as the address field is. */
export const MARGIN_BESIDE_SPOTIFY_MINI_PLAYER = 10;
const PADDING = 8;
const SIZE_OF_COVER = 40;
const HEIGHT_OF_BAR = 3;
/** How often the bar moves on. */
const ONE_TICK = 1000;
/** @type {Motion} */
const STEADILY_FOR_ONE_TICK = { duration: ONE_TICK, easing: "linear" };
/** @type {Motion} */
const CHANGING_SONG = { duration: 320, easing: "ease-out" };

const keepBetween = (least, value, most) => Math.min(Math.max(value, least), most);
const byId = (one, other) => one.id.localeCompare(other.id);
/** Behind the whole panel is an area that moves the window. */
const keepPress = (_event, cx) => cx.stop_propagation();

/** Make one in `init()` and keep it, because it has a timer. */
export class SpotifyMiniPlayer {
  /** @param {import("gpui-kit").Context} cx The one that `init()` gets. */
  constructor(cx) {
    /** What `spotify-remote` said when this was last drawn, for the timer. */
    this.player = null;
    this.isLooking = false;
    /** The bar is on its way to where the song will be then. */
    this.timeOfNextTick = Date.now() + ONE_TICK;
    cx.timer.every(ONE_TICK, (cx) => {
      this.timeOfNextTick = Date.now() + ONE_TICK;
      const player = this.player;
      if (player && Date.now() >= player.lookAgainAt) this.look(cx);
      if (player?.isPlaying) cx.notify();
    });
  }

  look(cx) {
    if (this.isLooking) return;
    this.isLooking = true;
    cx.spawn(async (cx) => {
      try {
        await runAction("spotify-remote.lookWhatPlays");
      } catch (error) {
        console.log(`spotify-mini-player: ${error.message}`);
      }
      this.isLooking = false;
      cx.notify();
    });
  }

  /**
   * @param {number} width Of the panel, in pixels: the bar needs its own width in pixels to move.
   * @param {(cx: any) => void} onRightClick
   */
  render(width, onRightClick) {
    const theme = getTheme();
    const { data: account } = readFromDataMod("spotify-remote", "account");
    const { data: player } = readFromDataMod("spotify-remote", "player");
    this.player = account?.isSignedIn ? player : null;
    if (!this.player) return div().flex_none();
    const widthInside = width - 2 * MARGIN_BESIDE_SPOTIFY_MINI_PLAYER - 2 * PADDING;
    return v_flex().id("spotify-mini-player").flex_none().mx(MARGIN_BESIDE_SPOTIFY_MINI_PLAYER).mb(2)
      .p(PADDING).gap(8).rounded(12).bg(theme.secondary)
      .on_mouse_down("left", keepPress)
      .on_mouse_down("right", (event, cx) => onRightClick(cx))
      .child(this.renderSongThatPlays(player))
      .child(this.renderProgressBar(player, widthInside))
      .child(this.renderButtons(player))
      .when(player.problem !== "", (box) => box.child(
        div().whitespace_normal().text_size(12).text_color(theme.destructive).child(player.problem)));
  }

  /**
   * The songs that come next are here too, and only the one that plays can be seen. The one that played before is
   * above its place and the others are below, so a new song comes up as the old one leaves upward.
   */
  renderSongThatPlays(player) {
    const theme = getTheme();
    const { songThatPlays, songThatPlayedBefore } = player;
    if (!songThatPlays) return this.renderNoSong();
    const songs = [songThatPlays, ...player.queuedSongs.slice(0, NEXT_SONGS_READY)];
    if (songThatPlayedBefore && !songs.some(({ id }) => id === songThatPlayedBefore.id)) songs.push(songThatPlayedBefore);
    songs.sort(byId);
    return div().id("song-that-plays").relative().flex_none().h(SIZE_OF_COVER).overflow_hidden().rounded(8)
      .cursor_pointer().tooltip("Show the queue")
      .on_click((event, cx) => run(cx, () => runAction("spotify-up-next-queue.openFloatingPanel")))
      .children(songs.map((song) => {
        const isPlaying = song.id === player.songThatPlays.id;
        const top = isPlaying ? 0 : song.id === songThatPlayedBefore?.id ? -10 : 10;
        return h_flex().id(`mini-${song.id}`).absolute().left(0).right(0).h(SIZE_OF_COVER).gap(10).items_center()
          .top(top).transition("top", CHANGING_SONG)
          .opacity(isPlaying ? 1 : 0).transition("opacity", CHANGING_SONG)
          .child(renderCover(song, SIZE_OF_COVER))
          .child(v_flex().flex_1().min_w_0().gap(1)
            .child(div().text_size(13).font_semibold().truncate().child(song.title))
            .child(div().text_size(12).truncate().text_color(theme.muted_foreground).child(song.artist)));
      }));
  }

  renderNoSong() {
    const theme = getTheme();
    return v_flex().flex_none().h(SIZE_OF_COVER).justify_center().gap(1)
      .child(div().text_size(13).font_semibold().truncate().child("Nothing is playing"))
      .child(div().text_size(12).truncate().text_color(theme.muted_foreground).child("Press play, or start a song"));
  }

  /** A new song has a new bar, which is where the song is at once and doesn't run back. */
  renderProgressBar(player, width) {
    const theme = getTheme();
    const played = findMillisecondsPlayed(player, this.timeOfNextTick);
    const share = keepBetween(0, played / Math.max(1, (player.songThatPlays?.seconds ?? 0) * 1000), 1);
    /** @type {Motion} */
    const motion = player.isPlaying ? STEADILY_FOR_ONE_TICK : { duration: 120, easing: "ease-out" };
    return div().relative().flex_none().h(HEIGHT_OF_BAR).rounded(2).bg(theme.border)
      .child(div().id(`mini-played-${player.countOfSongStarts}`).absolute().top(0).left(0)
        .h(HEIGHT_OF_BAR).rounded(2)
        .bg(player.isPlaying ? SPOTIFY_GREEN : theme.muted_foreground)
        .w(Math.round(share * width * 100) / 100).transition("width", motion));
  }

  /** The logo at one end and the button for the queue at the other, so that the three in the middle are in the middle. */
  renderButtons(player) {
    const theme = getTheme();
    return h_flex().flex_none().h(28).items_center()
      .child(h_flex().flex_none().size(28).items_center().justify_center()
        .child(Image.new(`${IMAGES}/spotify-logo.svg`).size(16)))
      .child(h_flex().flex_1().items_center().justify_center().gap(6)
        .child(renderQuietButton("mini-previous", "Start again, or the song before",
          renderPicture("skip-to-previous-button", 16),
          () => runAction("spotify-remote.startSongAgainOrSkipToPrevious")))
        .child(this.renderPlayOrPauseButton(player))
        .child(renderQuietButton("mini-next", "Next",
          renderPicture("skip-to-next-button", 16),
          () => runAction("spotify-remote.skipToNextSong"))))
      .child(renderQuietButton("mini-show-queue", "Show the queue",
        svg("icons/list-music.svg").size(16).text_color(theme.muted_foreground),
        () => runAction("spotify-up-next-queue.openFloatingPanel")));
  }

  /** Both pictures are there, and one fades into the other. */
  renderPlayOrPauseButton(player) {
    /** @type {Motion} */
    const fading = { duration: 140, easing: "ease-out" };
    const renderFading = (name, isShown) => div().id(`mini-${name}`).absolute().top(0).left(0)
      .opacity(isShown ? 1 : 0).transition("opacity", fading)
      .child(renderPicture(name, 28));
    return div().id("mini-play-or-pause").relative().flex_none().size(28).rounded_full().cursor_pointer()
      .tooltip(player.isPlaying ? "Pause" : "Play")
      .hover((button) => button.opacity(0.88))
      .active((button) => button.opacity(0.7))
      .on_click((event, cx) => run(cx, () => runAction("spotify-remote.playOrPause", { shouldPlay: !player.isPlaying })))
      .child(renderFading("pause-button", player.isPlaying))
      .child(renderFading("play-button", !player.isPlaying));
  }
}

function renderQuietButton(id, tooltip, picture, act) {
  const theme = getTheme();
  return h_flex().id(id).flex_none().size(28).items_center().justify_center().rounded_full()
    .cursor_pointer().tooltip(tooltip)
    .hover((button) => button.bg(theme.accent))
    .active((button) => button.bg(theme.border))
    .on_click((event, cx) => run(cx, act))
    .child(picture);
}

/** How much of the song has played at `time`, which is as `Date.now()`. */
function findMillisecondsPlayed(player, time) {
  return player.millisecondsPlayedBefore + (player.isPlaying ? Math.max(0, time - player.playingSince) : 0);
}

/** The data mod keeps why a click failed, so what fails here is only logged. */
function run(cx, act) {
  cx.spawn(async () => {
    try {
      await act();
    } catch (error) {
      console.log(`spotify-mini-player: ${error.message}`);
    }
  });
}
