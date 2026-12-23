// The files that are being downloaded, and below them those that ended. The browser knows the
// first, and the data mod `downloads` remembers the others. It opens beside the downloads
// button beside the tabs, as a `frameless` floating panel, so it draws its own box. The same
// data mod opens it when a download starts.

import { View, div, svg } from "gpui-kit";
import { h_flex, v_flex } from "gpui-base";
import { runAction } from "core/actions";
import { readFromDataMod } from "core/data";
import { cancelDownload, getRunningDownloads, showFileInFinder } from "core/downloads";
import { getTheme } from "core/theme";
import { closeFloatingPanel } from "core/panel";
import { IconButton } from "core/ui";
import { raised, renderTitleBar, sunken } from "./windows-98.js";

const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/**
 * Which icon a file gets, by the end of its name.
 * @type {[string, RegExp][]}
 */
const ICONS = [
  ["file-image", /\.(png|jpe?g|gif|webp|svg|heic|avif|tiff?|bmp|ico)$/i],
  ["film", /\.(mp4|mov|mkv|webm|avi|m4v)$/i],
  ["music", /\.(mp3|m4a|wav|flac|aac|ogg)$/i],
  ["file-archive", /\.(zip|rar|7z|tar|gz|tgz|bz2|xz)$/i],
  ["package", /\.(dmg|pkg|app|exe|msi|iso)$/i],
  ["file-text", /\.(pdf|docx?|txt|md|rtf|pages|csv|xlsx?|pptx?|epub)$/i],
];

export default class DownloadsList extends View {
  init() {
    /** What went wrong with a button, and for which download. */
    this.problem = { id: "", text: "" };
  }

  render() {
    const running = getRunningDownloads();
    const { status, data, error } = readFromDataMod("downloads", "endedDownloads");
    const ended = data ?? [];
    const isEmpty = running.length === 0 && ended.length === 0;
    const theme = getTheme();
    // The margins are on the list and not on the box, because on the part that scrolls they make
    // it too tall, and then it scrolls when everything fits.
    const list = v_flex().flex_none().p(6).gap(2)
      // The last one that began is the one you look for, as below.
      .children([...running].reverse().map((download) => this.renderRunning(download)))
      .when(status === "error", (list) => list.child(this.renderNote(error ?? "")))
      .when(status === "missing", (list) => list.child(
        this.renderNote("Downloads aren't remembered, because the mod “downloads” isn't installed.")))
      .when(status === "ready" && isEmpty, (list) => list.child(this.renderEmpty()))
      .children(ended.map((download) => this.renderEnded(download)));
    return v_flex().id("downloads").w("25rem").p(3).bg(theme.surface).shadow(raised())
      .child(renderTitleBar("Downloads", () => closeFloatingPanel()))
      .child(div().m(6).p(2).bg(theme.background).shadow(sunken())
        .child(v_flex().id("downloads-rows").max_h("26rem").overflow_y_scroll().child(list)));
  }

  renderEmpty() {
    const theme = getTheme();
    return v_flex().flex_none().items_center().py(28).gap(10)
      .child(svg("icons/download.svg").size(22).text_color(theme.muted_foreground))
      .child(div().text_size(13).text_color(theme.muted_foreground).child("No downloads yet"));
  }

  renderNote(text) {
    return div().flex_none().p(12).whitespace_normal().text_color(getTheme().muted_foreground)
      .child(text);
  }

  renderRunning(download) {
    const { id, fileName, bytes, receivedBytes } = download;
    const theme = getTheme();
    // Without a size, or if the website was wrong about it, nobody knows how far it is.
    const hasSize = bytes !== null && bytes > 0 && receivedBytes <= bytes;
    const arrived = describeSize(receivedBytes);
    return this.renderRow(id, fileName, [
      this.renderDetail(hasSize ? `${arrived} of ${describeSize(bytes)}` : `${arrived} so far`),
    ], [
      IconButton.new(`cancel-${id}`, "x").small().tooltip("Cancel")
        .on_click(() => cancelDownload(id)),
    ], hasSize ? div().h(14).mt(4).p(2).bg(theme.background).shadow(sunken())
      .child(div().h_full().bg(theme.primary).w(`${(100 * receivedBytes) / bytes}%`))
      : null);
  }

  renderEnded(download) {
    const { id, fileName, file, url, bytes, endedAt, state, problem } = download;
    const hasFailed = state === "failed";
    const size = bytes === null || hasFailed ? "" : describeSize(bytes);
    const details = [nameWebsite(url), size, describeTime(endedAt)].filter(Boolean).join(" · ");
    return this.renderRow(id, fileName, [
      this.renderDetail(details),
      ...(hasFailed ? [this.renderProblem(`Failed: ${problem}`)] : []),
      ...(this.problem.id === id ? [this.renderProblem(this.problem.text)] : []),
    ], [
      IconButton.new(`show-${id}`, "folder-search").small().tooltip("Show in Finder")
        .disabled(hasFailed)
        .on_click((event, cx) => this.showInFinder(id, file, cx)),
      IconButton.new(`remove-${id}`, "x").small().tooltip("Remove from list")
        .on_click(() => runAction("downloads.removeFromList", { id })),
    ], null);
  }

  renderRow(id, fileName, details, buttons, progress) {
    const theme = getTheme();
    const icon = ICONS.find(([, ending]) => ending.test(fileName))?.[0] ?? "file";
    return h_flex().id(id).flex_none().items_center().p(8).gap(10)
      .hover((row) => row.bg(theme.accent))
      .child(h_flex().flex_none().size(36).justify_center().bg(theme.muted)
        .child(svg(`icons/${icon}.svg`).size(18).text_color(theme.muted_foreground)))
      .child(v_flex().flex_1().min_w_0().gap(2)
        .child(div().text_size(14).truncate().child(fileName))
        .children(details)
        .when(progress !== null, (row) => row.child(progress)))
      .child(h_flex().flex_none().gap(2).children(buttons));
  }

  renderDetail(text) {
    return div().text_size(12).truncate().text_color(getTheme().muted_foreground).child(text);
  }

  renderProblem(text) {
    return div().text_size(12).whitespace_normal().text_color(getTheme().destructive).child(text);
  }

  showInFinder(id, file, cx) {
    this.problem = { id: "", text: "" };
    try {
      showFileInFinder(file);
    } catch {
      // You may have moved or deleted it, which is no mistake.
      this.problem = { id, text: "The file isn't there any more." };
    }
    cx.notify();
  }
}

/** Like Finder, where a kilobyte is 1,000 bytes. */
function describeSize(bytes) {
  if (bytes < 1000) return `${bytes} bytes`;
  let size = bytes;
  for (const unit of ["KB", "MB", "GB"]) {
    size /= 1000;
    if (size < 999.5 || unit === "GB") return `${size < 10 ? size.toFixed(1) : Math.round(size)} ${unit}`;
  }
}

/** Nothing for a file that a page made itself without an address. */
function nameWebsite(url) {
  return /^(?:blob:)?https?:\/\/(?:[^/@]*@)?(?:www\.)?([^/:?#]+)/.exec(url)?.[1] ?? "";
}

function describeTime(time) {
  const then = new Date(time);
  const now = new Date();
  const twoDigits = (number) => String(number).padStart(2, "0");
  if (then.toDateString() === now.toDateString()) {
    return `${twoDigits(then.getHours())}:${twoDigits(then.getMinutes())}`;
  }
  const day = `${then.getDate()} ${MONTHS[then.getMonth()]}`;
  return then.getFullYear() === now.getFullYear() ? day : `${day} ${then.getFullYear()}`;
}
