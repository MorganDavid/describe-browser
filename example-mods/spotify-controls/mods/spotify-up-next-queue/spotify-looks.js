// How a cover and the pictures of the buttons look. `vertical-tabs` and `spotify-up-next-queue`
// each have this file, because a mod can't import from another.

import { h_flex } from "gpui-base";
import { svg } from "gpui-kit";
import { getTheme } from "core/theme";
import { Image } from "core/ui";

/** @type {`#${string}`[]} */
const COLOURS_OF_COVERS = ["#c2577a", "#7b5cc9", "#3f78c4", "#2c8c86", "#b8743a", "#5b7f45", "#8a5a9e", "#4b6275"];

/**
 * In the place of the real cover: a mod can only show pictures from `images/`, not from a website.
 * A song always has the same colour.
 */
export function renderCover(song, size) {
  let sum = 0;
  for (const letter of song.uri) sum = (sum * 31 + letter.charCodeAt(0)) % 9973;
  return h_flex().flex_none().size(size).items_center().justify_center().rounded(size > 40 ? 8 : 6)
    .bg(COLOURS_OF_COVERS[sum % COLOURS_OF_COVERS.length])
    .child(svg("icons/music.svg").size(Math.round(size * 0.45)).text_color("#ffffff"));
}

export function isThemeDark() {
  const { background } = getTheme();
  const part = (at) => parseInt(background.slice(at, at + 2), 16);
  return part(1) + part(3) + part(5) < 3 * 128;
}

/** `name` is such as `play-button`. Each is there for a dark and for a light theme. */
export function renderPicture(name, size) {
  return Image.new(`spotify-queue/${name}-on-${isThemeDark() ? "dark" : "light"}.svg`).size(size);
}
