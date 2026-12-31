// The Spotify queue over the page: what plays now, and what is up next.
//
// It is a `frameless` floating panel at `bottomLeft` in `layout.json`, so it draws its own box,
// and opens over the page beside the tabs, as the downloads do. The small player at the bottom
// of `vertical-tabs` opens it, and a click outside or Escape closes it.
//
// The data mod `spotify-remote` knows what plays and what is up next, so this and the small
// player always agree. Spotify lets nobody change the order of its queue, so rows can't be dragged.
//
// Everything that moves is a `transition()` or a `spring()`, which GPUI runs without this file.
// So each song has one row, and only where it is meant to be changes.

import { View, div, svg } from "gpui-kit";
import { h_flex, v_flex } from "gpui-base";
import { runAction } from "core/actions";
import { readFromDataMod } from "core/data";
import { getTheme } from "core/theme";
import { Image } from "core/ui";
import { isThemeDark, renderCover, renderPicture } from "./spotify-looks.js";

const WIDTH_OF_BOX = 340;
const CORNER_RADIUS_OF_BOX = 18;

/** @typedef {import("gpui-shell").TransitionPolicy} Motion */

/**
 * The entrance: the box grows out of its corner with a little overshoot while it fades in, and
 * then the songs of the queue come up one after another.
 */
const BOX_GROWS = { response: 420, damping: 0.74 };
/** @type {Motion} */
const BOX_FADES_IN = { duration: 160, easing: "ease-out" };
/** How large the box is when it starts to grow, from 0 to 1. */
const SHARE_OF_WIDTH_BEFORE_GROWING = 0.72;
const SHARE_OF_HEIGHT_BEFORE_GROWING = 0.4;
/** How much later each song of the queue comes than the one above it, and how far below its place it starts. */
const DELAY_BETWEEN_SONGS_AT_ENTRANCE = 45;
const DELAY_OF_FIRST_SONG_AT_ENTRANCE = 120;
const SONGS_RISE_AT_ENTRANCE = 16;
const ENTRANCE_TAKES = 900;
/** Long enough for GPUI to draw the box once where it starts, so that it grows from there. */
const ONE_FRAME = 32;
/** An open box is drawn at least once a second, for the time of the song. */
const CLOSED_IF_NOT_DRAWN_FOR = 1500;

const SPOTIFY_GREEN = "#1ED760";
/** For text and icons on a light theme, where the other can't be read. */
const DARKER_GREEN = "#137a38";
const IMAGES = "spotify-queue";

const PADDING = 16;
const HEIGHT_OF_QUEUE_ROW = 52;
const SPACE_BETWEEN_QUEUE_ROWS = 4;
/** The others are there when you scroll. */
const ROWS_IN_SIGHT = 5;
/** How many of the next songs are at the top unseen, so that they can come up. */
const NEXT_SONGS_READY = 3;
/** While the box is open, for songs that were added somewhere else. */
const LOOK_AT_QUEUE_EVERY = 30_000;
const WIDTH_OF_PROGRESS_BAR = WIDTH_OF_BOX - 2 * PADDING;
/** How often the time and the bar move on. */
const ONE_TICK = 1000;
/** @type {Motion} */
const STEADILY_FOR_ONE_TICK = { duration: ONE_TICK, easing: "linear" };
/** @type {Motion} */
const CHANGING_SONG = { duration: 320, easing: "ease-out" };
const ROWS_SETTLE = { response: 320, damping: 0.82 };
/** Sizes of the parts of the box, from the top, so that its height is known in pixels. */
const HEIGHTS = {
  caption: 20,
  spaceBelowCaption: 14,
  songThatPlays: 56,
  spaceBelowSong: 16,
  progressBar: 4,
  spaceBelowBar: 7,
  times: 14,
  spaceBelowTimes: 4,
  buttons: 40,
  spaceBelowButtons: 16,
  line: 1,
  spaceBelowLine: 14,
  upNext: 16,
  spaceBelowUpNext: 8,
};
const HEIGHT_ABOVE_QUEUE = PADDING + Object.values(HEIGHTS).reduce((sum, height) => sum + height, 0);
const SPACE_BELOW_QUEUE = 10;

const describeTime = (seconds) => `${Math.floor(seconds / 60)}:${String(Math.floor(seconds % 60)).padStart(2, "0")}`;
const keepBetween = (least, value, most) => Math.min(Math.max(value, least), most);
const byId = (one, other) => one.id.localeCompare(other.id);

export default class SpotifyUpNextQueue extends View {
  init(props, cx) {
    /**
     * The mod starts with the browser, not when the box opens, and nothing says when it opens.
     * But a closed box is not drawn. So when it is drawn after a while without, it has just
     * opened: it is drawn small once, and grows from there.
     */
    this.openedAt = 0;
    this.drawnAt = 0;
    this.hasGrownOpen = false;
    /** While the songs of the queue still come up one after another. */
    this.isEntering = true;
    // Draws again for each step of the entrance. Afterwards it does nothing.
    cx.timer.every(ONE_FRAME, (cx) => {
      if (Date.now() - this.openedAt >= 3 * ONE_FRAME + ENTRANCE_TAKES) return;
      cx.notify();
    });

    this.lookedAtQueueAt = 0;
    /** The bar is on its way to where the song will be then. */
    this.timeOfNextTick = Date.now() + ONE_TICK;

    cx.timer.every(ONE_TICK, (cx) => {
      this.timeOfNextTick = Date.now() + ONE_TICK;
      if (Date.now() - this.drawnAt > CLOSED_IF_NOT_DRAWN_FOR) return;
      // Once soon after the box has opened, and then now and then.
      if (this.lookedAtQueueAt < this.openedAt || Date.now() - this.lookedAtQueueAt > LOOK_AT_QUEUE_EVERY) {
        this.lookedAtQueueAt = Date.now();
        this.run(cx, () => runAction("spotify-remote.lookWhatPlays", { withQueue: true }));
      }
      cx.notify();
    });
  }

  /**
   * The box itself, because the panel is `frameless`. It grows out of the corner where its
   * button is. What is in it keeps its size and stays in that corner, so the box uncovers it.
   */
  render() {
    const now = Date.now();
    if (now - this.drawnAt > CLOSED_IF_NOT_DRAWN_FOR) this.openedAt = now;
    this.drawnAt = now;
    this.hasGrownOpen = now - this.openedAt >= ONE_FRAME;
    this.isEntering = now - this.openedAt < ONE_FRAME + ENTRANCE_TAKES;
    const theme = getTheme();
    const { data: player } = readFromDataMod("spotify-remote", "player");
    const songsInQueue = keepBetween(1, player?.queuedSongs.length ?? ROWS_IN_SIGHT, ROWS_IN_SIGHT);
    const heightOfBox = HEIGHT_ABOVE_QUEUE + songsInQueue * HEIGHT_OF_QUEUE_ROW + SPACE_BELOW_QUEUE;
    const hasGrown = this.hasGrownOpen;
    return div().id("spotify-up-next-queue").relative().flex_none().overflow_hidden()
      .rounded(CORNER_RADIUS_OF_BOX).bg(theme.background).border_1().border_color(theme.border).shadow_xl()
      .w(hasGrown ? WIDTH_OF_BOX : WIDTH_OF_BOX * SHARE_OF_WIDTH_BEFORE_GROWING).spring("width", BOX_GROWS)
      .h(hasGrown ? heightOfBox : heightOfBox * SHARE_OF_HEIGHT_BEFORE_GROWING).spring("height", BOX_GROWS)
      .opacity(hasGrown ? 1 : 0).transition("opacity", BOX_FADES_IN)
      .children(player ? [this.renderEverythingInBox(player, heightOfBox)] : []);
  }

  renderEverythingInBox(player, heightOfBox) {
    const theme = getTheme();
    return v_flex().absolute().left(-1).bottom(-1).w(WIDTH_OF_BOX).h(heightOfBox).px(PADDING).pt(PADDING)
      .child(this.renderCaption(player))
      .child(div().flex_none().h(HEIGHTS.spaceBelowCaption))
      .child(this.renderSongThatPlays(player))
      .child(div().flex_none().h(HEIGHTS.spaceBelowSong))
      .child(this.renderProgressBar(player))
      .child(div().flex_none().h(HEIGHTS.spaceBelowBar))
      .child(this.renderTimes(player))
      .child(div().flex_none().h(HEIGHTS.spaceBelowTimes))
      .child(this.renderPlayerButtons(player))
      .child(div().flex_none().h(HEIGHTS.spaceBelowButtons))
      .child(div().flex_none().h(HEIGHTS.line).bg(theme.border))
      .child(div().flex_none().h(HEIGHTS.spaceBelowLine))
      .child(div().flex_none().h(HEIGHTS.upNext).text_size(12).font_semibold()
        .text_color(theme.muted_foreground).child("Up next"))
      .child(div().flex_none().h(HEIGHTS.spaceBelowUpNext))
      .child(this.renderQueue(player));
  }

  renderCaption(player) {
    const theme = getTheme();
    const green = isThemeDark() ? SPOTIFY_GREEN : DARKER_GREEN;
    return h_flex().flex_none().h(HEIGHTS.caption).gap(8).items_center()
      .child(Image.new(`${IMAGES}/spotify-logo.svg`).size(18))
      .child(div().flex_none().text_size(12).font_semibold().text_color(theme.muted_foreground)
        .child(player.isPlaying ? "Now playing" : "Paused"))
      .when(player.device !== "", (caption) => caption
        .child(h_flex().flex_1().min_w_0().gap(6).items_center().justify_end()
          .child(svg("icons/monitor-speaker.svg").flex_none().size(14).text_color(green))
          .child(div().min_w_0().truncate().text_size(12).text_color(green).child(player.device))));
  }

  /**
   * The songs that come next are here too, and only the one that plays can be seen. The one that played before is
   * above its place and the others are below, so a new song comes up as the old one leaves upward.
   */
  renderSongThatPlays(player) {
    const theme = getTheme();
    const { songThatPlays, songThatPlayedBefore } = player;
    if (!songThatPlays) {
      return h_flex().flex_none().h(HEIGHTS.songThatPlays).text_size(16).font_semibold().child("Nothing is playing");
    }
    const songs = [songThatPlays, ...player.queuedSongs.slice(0, NEXT_SONGS_READY)];
    if (songThatPlayedBefore && !songs.some(({ id }) => id === songThatPlayedBefore.id)) songs.push(songThatPlayedBefore);
    songs.sort(byId);
    return div().relative().flex_none().h(HEIGHTS.songThatPlays)
      .children(songs.map((song) => {
        const isPlaying = song.id === player.songThatPlays.id;
        const top = isPlaying ? 0 : song.id === songThatPlayedBefore?.id ? -12 : 14;
        return h_flex().id(`at-the-top-${song.id}`).absolute().left(0).right(0).h(HEIGHTS.songThatPlays)
          .gap(14).items_center()
          .top(top).transition("top", CHANGING_SONG)
          .opacity(isPlaying ? 1 : 0).transition("opacity", CHANGING_SONG)
          .child(renderCover(song, 56))
          .child(v_flex().flex_1().min_w_0().gap(3)
            .child(div().text_size(16).font_semibold().truncate().child(song.title))
            .child(div().text_size(13).truncate().text_color(theme.muted_foreground).child(song.artist)));
      }));
  }

  /** A new song has a new bar, which is where the song is at once and doesn't run back. */
  renderProgressBar(player) {
    const theme = getTheme();
    const played = this.findMillisecondsPlayed(player, this.timeOfNextTick);
    const share = keepBetween(0, played / Math.max(1, (player.songThatPlays?.seconds ?? 0) * 1000), 1);
    /** @type {Motion} */
    const motion = player.isPlaying ? STEADILY_FOR_ONE_TICK : { duration: 120, easing: "ease-out" };
    return div().relative().flex_none().h(HEIGHTS.progressBar).rounded(2).bg(theme.secondary)
      .child(div().id(`played-${player.countOfSongStarts}`).absolute().top(0).left(0)
        .h(HEIGHTS.progressBar).rounded(2)
        .bg(player.isPlaying ? SPOTIFY_GREEN : theme.muted_foreground)
        .w(Math.round(share * WIDTH_OF_PROGRESS_BAR * 100) / 100).transition("width", motion));
  }

  renderTimes(player) {
    const theme = getTheme();
    const seconds = player.songThatPlays?.seconds ?? 0;
    const played = Math.min(this.findMillisecondsPlayed(player, Date.now()) / 1000, seconds);
    return h_flex().flex_none().h(HEIGHTS.times).text_size(11).text_color(theme.muted_foreground)
      .child(div().flex_1().child(describeTime(played)))
      .child(div().flex_none().child(describeTime(seconds)));
  }

  renderPlayerButtons(player) {
    const theme = getTheme();
    const green = isThemeDark() ? SPOTIFY_GREEN : DARKER_GREEN;
    return h_flex().flex_none().h(HEIGHTS.buttons).items_center().justify_center().gap(14)
      .child(this.renderQuietButton("shuffle", player.isShuffled ? "Stop shuffling" : "Shuffle",
        svg("icons/shuffle.svg").size(16).text_color(player.isShuffled ? green : theme.muted_foreground),
        (cx) => this.run(cx, () => runAction("spotify-remote.shuffleOrNot"))))
      .child(this.renderQuietButton("previous", "Start again, or the song before",
        renderPicture("skip-to-previous-button", 20),
        (cx) => this.run(cx, () => runAction("spotify-remote.startSongAgainOrSkipToPrevious"))))
      .child(this.renderPlayOrPauseButton(player))
      .child(this.renderQuietButton("next", "Next",
        renderPicture("skip-to-next-button", 20),
        (cx) => this.run(cx, () => runAction("spotify-remote.skipToNextSong"))))
      // As wide as the button at the other end, so that play is in the middle.
      .child(div().flex_none().size(36));
  }

  renderQuietButton(id, tooltip, picture, act) {
    const theme = getTheme();
    return h_flex().id(id).flex_none().size(36).items_center().justify_center().rounded_full()
      .cursor_pointer().tooltip(tooltip)
      .hover((button) => button.bg(theme.accent))
      .active((button) => button.bg(theme.border))
      .on_click((event, cx) => act(cx))
      .child(picture);
  }

  /** Both pictures are there, and one fades into the other. */
  renderPlayOrPauseButton(player) {
    /** @type {Motion} */
    const fading = { duration: 140, easing: "ease-out" };
    const renderFading = (name, isShown) => div().id(name).absolute().top(0).left(0)
      .opacity(isShown ? 1 : 0).transition("opacity", fading)
      .child(renderPicture(name, 40));
    return div().id("play-or-pause").relative().flex_none().size(40).rounded_full().cursor_pointer()
      .tooltip(player.isPlaying ? "Pause" : "Play")
      .hover((button) => button.opacity(0.88))
      .active((button) => button.opacity(0.7))
      .on_click((event, cx) => this.run(cx, () => runAction("spotify-remote.playOrPause", { shouldPlay: !player.isPlaying })))
      .child(renderFading("pause-button", player.isPlaying))
      .child(renderFading("play-button", !player.isPlaying));
  }

  /**
   * Each song has one row, with its place in pixels, so that it slides there when a song starts.
   * The row of the song that plays is out of sight above the queue.
   */
  renderQueue(player) {
    const theme = getTheme();
    const queue = player.queuedSongs;
    if (queue.length === 0) {
      return div().flex_none().h(HEIGHT_OF_QUEUE_ROW).pt(8).text_size(13).text_color(theme.muted_foreground)
        .child("Nothing is up next.");
    }
    const rows = queue.map((song, index) => ({ song, index }));
    if (player.songThatPlays) rows.push({ song: player.songThatPlays, index: -1 });
    rows.sort((one, other) => byId(one.song, other.song));
    return div().id("queue").flex_none().mx(-8).h(Math.min(queue.length, ROWS_IN_SIGHT) * HEIGHT_OF_QUEUE_ROW)
      .overflow_y_scroll()
      .child(div().relative().flex_none().h(queue.length * HEIGHT_OF_QUEUE_ROW)
        .children(rows.map(({ song, index }) => this.renderQueueRow(song, index))));
  }

  /**
   * @param {{ id: string, uri: string, title: string, artist: string, seconds: number }} song
   * @param {number} index -1 for the one that plays now.
   */
  renderQueueRow(song, index) {
    const theme = getTheme();
    const isPlayingNow = index === -1;
    const isWaitingToEnter = !this.hasGrownOpen;
    // At the entrance, each song waits a little longer than the one above it.
    const delay = DELAY_OF_FIRST_SONG_AT_ENTRANCE + keepBetween(0, index, ROWS_IN_SIGHT) * DELAY_BETWEEN_SONGS_AT_ENTRANCE;
    /** @type {Motion} */
    const fading = this.isEntering ? { duration: 260, delay, easing: "ease-out" } : CHANGING_SONG;
    const place = isPlayingNow ? -HEIGHT_OF_QUEUE_ROW / 2
      : index * HEIGHT_OF_QUEUE_ROW + (isWaitingToEnter ? SONGS_RISE_AT_ENTRANCE : 0);
    const row = h_flex().id(`in-queue-${song.id}`).absolute().left(0).right(0)
      .h(HEIGHT_OF_QUEUE_ROW - SPACE_BETWEEN_QUEUE_ROWS).px(8).gap(12).items_center().rounded(10)
      .opacity(isPlayingNow || isWaitingToEnter ? 0 : 1).transition("opacity", fading)
      .when(!isPlayingNow, (row) => row.hover((row) => row.bg(theme.accent)))
      .child(renderCover(song, 36))
      .child(v_flex().flex_1().min_w_0().gap(2)
        .child(div().text_size(14).truncate().child(song.title))
        .child(div().text_size(12).truncate().text_color(theme.muted_foreground).child(song.artist)))
      .child(div().flex_none().text_size(12).text_color(theme.muted_foreground).child(describeTime(song.seconds)))
      .top(place);
    return this.isEntering
      ? row.transition("top", { duration: 320, delay, easing: "ease-out" })
      : row.spring("top", ROWS_SETTLE);
  }

  /** How much of the song has played at `time`, which is as `Date.now()`. */
  findMillisecondsPlayed(player, time) {
    return player.millisecondsPlayedBefore + (player.isPlaying ? Math.max(0, time - player.playingSince) : 0);
  }

  /** The data mod keeps why a click failed, so what fails here is only logged. */
  run(cx, act) {
    cx.spawn(async () => {
      try {
        await act();
      } catch (error) {
        console.log(`spotify-up-next-queue: ${error.message}`);
      }
    });
  }
}
