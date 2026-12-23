// Searches the pages you visited, and writes them to a file that a spreadsheet can open.

import { View, div } from "gpui-kit";
import { Button, Input, InputState, v_flex } from "gpui-base";
import { mkdir, writeFile } from "fs/promises";
import { readFromDataMod } from "core/data";
import { openTab } from "core/tabs";

const FOLDER = `${process.env.HOME}/Documents/change-browse`;
const MOST_VISITS = 5_000;

export default class HistoryPanel extends View {
  init() {
    this.message = "";
    /** Whether to write the file as soon as every visit is there. */
    this.isExporting = false;
    this.field = InputState.new({ placeholder: "Search your history" });
    this.field.on("change", (event, cx) => cx.notify());
  }

  render(cx) {
    const { data, error } = readFromDataMod("history", "visits", { search: this.field.value() });
    return v_flex().size_full().p(8).gap(8)
      .child(Input.new(this.field).h(28).px(10).bg("#ffffff").border_1().border_color("#d4d4d8"))
      .child(Button.new("export").flex_none().px(8).py(4).rounded(6).bg("#e4e4e7")
        .child("Export everything")
        .on_click((event, cx) => this.startExport(cx)))
      .child(div().whitespace_normal().child(error ?? this.message))
      .when(this.isExporting, (panel) => panel.child(this.renderExport(cx)))
      .child(v_flex().id("visits").flex_1().min_h_0().overflow_y_scroll().gap(4)
        .children((data ?? []).map(({ id, url, title }) =>
          div().id(id).flex_none().truncate().px(8).py(4).rounded(6)
            .hover((row) => row.bg("#e4e4e7"))
            .child(title || url)
            .on_click(() => openTab(url)))));
  }

  startExport(cx) {
    this.isExporting = true;
    this.message = "";
    cx.notify();
  }

  /** Queries can be read only while drawing, so the file is written from here. */
  renderExport(cx) {
    const { status, data } = readFromDataMod("history", "visits", { limit: MOST_VISITS });
    if (status === "loading") return "Reading …";
    this.isExporting = false;
    cx.spawn(async (cx) => {
      this.message = await this.writeVisits(data ?? []);
      cx.notify();
    });
    return "Writing …";
  }

  async writeVisits(visits) {
    const rows = visits.map(({ visitedAt, title, url }) =>
      [new Date(visitedAt).toISOString(), title, url].map(quote).join(","));
    const file = `${FOLDER}/history.csv`;
    try {
      await mkdir(FOLDER, { recursive: true });
      await writeFile(file, ["time,title,address", ...rows, ""].join("\n"));
      return `Wrote ${visits.length} visits to ${file}`;
    } catch (error) {
      return `Could not write the file: ${error.message}`;
    }
  }
}

/** A spreadsheet would run text that begins like a formula, and websites choose titles. */
function quote(text) {
  const harmless = /^[=+\-@\t\r]/.test(text) ? `'${text}` : text;
  return `"${harmless.replaceAll('"', '""')}"`;
}
