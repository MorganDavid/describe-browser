// The files that are being downloaded, and below them those that ended. The browser knows the
// first, and the data mod `downloads` remembers the others. It is made for a floating panel,
// which the same data mod opens when a download starts, but works in any.

import { View, div } from "gpui-kit";
import { h_flex, v_flex } from "gpui-base";
import { runAction } from "core/actions";
import { readFromDataMod } from "core/data";
import { cancelDownload, getRunningDownloads, showFileInFinder } from "core/downloads";
import { getTheme } from "core/theme";
import { IconButton } from "core/ui";

const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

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
    return v_flex().id("downloads").size_full().overflow_y_scroll().px(8).py(8).gap(2)
      // The last one that began is the one you look for, as below.
      .children([...running].reverse().map((download) => this.renderRunning(download)))
      .when(status === "error", (list) => list.child(this.renderNote(error ?? "")))
      .when(status === "missing", (list) => list.child(
        this.renderNote("Downloads aren't remembered, because the mod “downloads” isn't installed.")))
      .when(status === "ready" && isEmpty, (list) => list.child(
        this.renderNote("Files that you download appear here.")))
      .children(ended.map((download) => this.renderEnded(download)));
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
    ], hasSize ? div().h(4).mt(4).rounded(2).bg(theme.secondary)
      .child(div().h_full().rounded(2).bg(theme.primary).w(`${(100 * receivedBytes) / bytes}%`))
      : null);
  }

  renderEnded(download) {
    const { id, fileName, file, url, bytes, endedAt, state, problem } = download;
    const hasFailed = state === "failed";
    const size = bytes === null || hasFailed ? "" : describeSize(bytes);
    const details = [nameWebsite(url), size, describeTime(endedAt)].filter(Boolean).join(", ");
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
    return h_flex().id(id).flex_none().items_center().px(10).py(8).gap(8).rounded(8)
      .child(v_flex().flex_1().min_w_0().gap(2)
        .child(div().truncate().child(fileName))
        .children(details)
        .when(progress !== null, (row) => row.child(progress)))
      .child(h_flex().flex_none().gap(2).children(buttons));
  }

  renderDetail(text) {
    return div().text_size(13).truncate().text_color(getTheme().muted_foreground).child(text);
  }

  renderProblem(text) {
    return div().text_size(13).whitespace_normal().text_color(getTheme().destructive).child(text);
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
