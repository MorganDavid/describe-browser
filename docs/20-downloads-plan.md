# 20. Downloads: plan

Written on 14 December 2026, and built on the same day, with two changes: [the button](#the-button) and [what happens while you choose](#what-was-found-out). Everything is [decided](#decisions).

**The goal: mods make every choice about downloads, and the browser only moves the bytes.** The shipped mods ask you where to save each file, remember what you downloaded, and show it in a floating panel at the top right. You can replace each of them.

## Who does what

| Part | Who |
|---|---|
| Deciding where a file goes: ask you, a folder, or nowhere | **A data mod**, `downloads` |
| Remembering downloads that finished or failed | **The same data mod**, with `saveItem` |
| Showing the list | **A view mod**, `downloads-list` |
| The button in the address bar, and opening the list when a download starts | **A view mod**, `address-bar` |
| The save dialog, downloading, progress and canceling | **The browser** |
| Which downloads run now | **The browser**, in memory only. They end when it quits |

**Nothing about downloads is in `core.db`.** History works the same way: the browser says what happened, and a mod keeps it. So a data mod that is broken when a download ends misses it in the list. The file is still there.

## How it worked before

All of it was in [`src/web/downloads.rs`](../src/web/downloads.rs).

- A download starts if the link has the attribute `download`, if the website sends `Content-Disposition: attachment`, or if WebKit can't show the file.
- It goes to `~/Downloads` without asking. If the name is taken, it becomes `report 2.pdf`. The file is marked for macOS to check.
- If it fails, the half file is deleted, and only the terminal says so.
- Mods hear nothing. There is no list, progress or way to cancel.
- Quitting halfway probably leaves half a file that looks complete.

## What happens to one download

1. WebKit says that a file is coming, and what it is called.
2. The browser asks `download.onStartDecision`.
3. The file begins to arrive in `unfinished-downloads/` in the browser's data folder. If the answer was `ask`, the save dialog is open meanwhile, for as long as you need. Cancel stops the download and deletes what was there, and no mod hears of it.
4. Once its place is known, the file moves there as `report.pdf.download`, so you see in Finder that it isn't complete. Views see its progress. When it is complete, it is marked for macOS to check and gets its real name.
5. Data mods hear `download.onFinish` or `download.onFail`, and `downloads` saves it.

**Why not straight to its place?** Then a file that looks complete always is. Replacing also needs it: the save dialog offers "Replace", but WebKit refuses to write to a file that exists. The old file stays until the new one is complete.

## What a mod writes

### The data mod `downloads`

```js
import { deleteItem, getAllItems, saveItem } from "core/data";

/** @satisfies {import("core/data").DataMod} */
const dataMod = {
  decisions: {
    "download.onStartDecision": () => ({ where: "ask" }),
  },
  events: {
    "download.onFinish": ({ download }) => remember(download, "finished", ""),
    "download.onFail": ({ download, problem }) => remember(download, "failed", problem),
  },
  queries: {
    /** The last one first. */
    endedDownloads: async () => (await getAllItems()).reverse(),
  },
  actions: {
    /** Only from the list. The file stays. */
    removeFromList: ({ id }) => deleteItem(id),
  },
};
export default dataMod;

async function remember({ fileName, file, url, bytes, startedAt }, state, problem) {
  await saveItem({ fileName, file, url, bytes, startedAt, state, problem, endedAt: Date.now() });
}
```

The real one also deletes the oldest after 1,000, because a mod can read at most 10,000 items.

### One of your own

Mods of yours are asked before the shipped ones. So this is enough to change where PDFs go, and the list still works:

```js
decisions: {
  "download.onStartDecision": ({ fileName }) => {
    if (fileName.endsWith(".pdf")) return { where: "folder", folder: "~/Documents/PDFs" };
  },
},
```

### The decision

It gets `{ tabId, url, fileName, bytes }`. `bytes` is `null` if the website doesn't say.

| Answer | Means |
|---|---|
| `{ where: "ask" }` | Show the save dialog. It starts in `~/Downloads` |
| `{ where: "folder", folder }` | Save it there, without asking. The folder is made if it isn't there |
| `{ where: "nowhere" }` | Don't download it |
| Nothing | Ask the next mod. If nobody answers, the browser shows the save dialog |

**A mod can't show the dialog itself**, because a decision must come within 150 milliseconds. It answers `ask`, and the browser waits for you as long as you need.

### The events

| Event | When | Gets |
|---|---|---|
| `download.onFinish` | The file is in its place | `{ download }` |
| `download.onFail` | It stopped because of a problem. Not if you canceled it | `{ download, problem }` |

`download` is `{ id, tabId, fileName, file, url, bytes, startedAt }`. `file` is the full path. `id` is only for this run of the browser. Don't give it to `saveItem`, which makes its own.

### `core/downloads`, for view mods

| Function | Does |
|---|---|
| `getRunningDownloads()` | Those that run now, each with `receivedBytes`. Your view draws again when this changes, at most twice a second |
| `cancelDownload(id)` | Stops it and deletes what was there |
| `showFileInFinder(file)` | Opens Finder with the file selected. An error if it has gone |

**No function opens a file**, because that could run a program.

**Why only view mods?** If data mods could read progress, their queries would run again twice a second during every download.

## The list

- **A floating panel at the top right**, like the search box of Cmd+F. Each position has room for one, so opening either closes the other.
- **It opens by itself when a download starts**: after you press Save, or at once if a mod chose the folder. [The button](#the-button) does that.
- **It stays until you close it**, with × or Escape. You can use the page meanwhile, because `closeOnClickOutside` is `false`.
- **Running downloads come first**, with a progress bar and a cancel button. Without a known size, it says how much has arrived.
- **Then the ended ones**, the last one first: name, website, size and when. A failed one says why.
- **Each ended one has two buttons:** "Show in Finder" and "Remove from list".
- **It opens with Cmd+Shift+J**, and with "Show Downloads…" in the menu Tabs.

```json
{ "mod": "downloads-list", "position": "topRight", "width": 380, "height": 480, "closeOnClickOutside": false }
```

## The button

**A download icon at the right end of `address-bar`.** Clicking it opens the list. It has a dot while something is downloading.

This was planned as a mod of its own, `downloads-button`, in one row with the address bar. But then hiding the address bar left a row with only that button.

**It also opens the list when a download starts**, because it is nearly always on screen. The list itself isn't drawn while it is closed, and a data mod can't open panels. One view mod can already open another:

```js
runAction("downloads-list.openFloatingPanel");
```

- `runAction` is refused while drawing. So the button compares the running downloads with those it knew, and opens the list just after drawing, in `cx.spawn`.
- It opens the list once for each new download. If you close it, it stays closed until the next one starts.
- While the address bar is hidden, the list doesn't open by itself. Cmd+Shift+J still opens it.
- **Opening a floating panel also gives it the keyboard.** After the save dialog that hardly matters. But if a mod chose the folder, you may be typing in a page at that moment. Escape closes the list and gives the keyboard back.

If you have your own `layout.json`, it replaces the shipped one, so add the list and the menu item yourself.

The plan for [view mods in a tab](19-mods-in-tabs-plan.md) also names downloads. Nothing here is in its way: the same view mod could open in a tab later.

## Safety

- **A website chooses the name.** It is cleaned as today: no `/`, no dot at the start, not too long.
- **`folder` never replaces a file.** It becomes `report 2.pdf`. Only you can replace one, in the save dialog.
- **Mods can't choose some folders:** your setup folder, the shipped mods, the browser's data folder, `~/Library`, and hidden folders. There, a file from a website could be run by itself. Links that lead there are refused too. The answer is then an error that the problem list shows, and you are asked instead.
- **Each file is marked for macOS to check before it is moved**, so it is never in its place without the mark.
- **Save dialogs wait in line** with the other questions of websites, so a website can't open ten at once.

## The boxes

| Box | Change |
|---|---|
| **Downloads**, new: `src/downloads.rs` | Owns which downloads run. It asks for a decision, cleans and checks names and folders, and moves files. Knows nothing of WebKit |
| **Web engine** | Only reports: a download wants a place, has progress, finished or failed. Each comes with a way to answer or cancel. What chooses the name and folder moves out |
| **Page questions** | One more question: where to save a file |
| **Core API** | `core/downloads`, two events and one decision |
| **Change notifier** | A new key, `Downloads`. Data mods don't hear it |
| **Storage, data mods** | No change |

`tell_data_mods` takes only events of the browser box today, so it must accept those of the downloads box too. Update [the map](architecture.html) in the same change.

## Steps

Each works without the next.

| Step | Size | What you can do after it |
|---|---|---|
| 1. The downloads box, the save dialog and unfinished files | M | Choose where each file goes |
| 2. The decision, both events and the mod `downloads` | M | Change it with a mod. Downloads are remembered |
| 3. `core/downloads`, the mod `downloads-list`, and the button in `address-bar` | M | See, cancel and find your downloads |

### What was found out

With the real WebKit, on macOS 27.2:

| Question | Answer |
|---|---|
| Can the answer about the place wait for minutes, while the dialog is open? | **Yes**, WebKit waits. But an address that the browser loads itself gave up after 60 seconds, the usual limit of a request. So that limit is now an hour |
| Does the website wait too? | **Not always.** WebKit reads only about 1 MB before it has the answer. A server that hangs up after 60 seconds of silence then cuts off a larger file. So the file arrives while you choose |
| How do other browsers do it? | The same way. [Chrome](https://chromium.googlesource.com/chromium/src/+/main/components/download/internal/common/download_item_impl.cc) and [Firefox](https://github.com/mozilla-firefox/firefox/blob/main/uriloader/exthandler/nsExternalHelperAppService.cpp) begin before you choose, in a temporary file. Then it moves to your folder, as `.crdownload` or `.part`, until it is complete |
| Can a file be renamed while WebKit writes to it? | **Yes**, but Apple doesn't promise it. `tests/site_mods_in_webkit.rs` does it with every run. If it ever fails, the file only appears when it is complete |
| Does the download go on if its tab closes meanwhile? | Yes |
| Does canceling also report a failure? | No. But it leaves a part of the file, so the browser deletes that |
| Can the button open the list from `cx.spawn` after drawing, without a warning about a loop? | Yes, also with ten downloads that start together |
| Does macOS ask for permission when a file is moved to a folder that you chose in the dialog? | **Not tried yet**, because only a person can press the button in the dialog. The step `download_a_file` of the checklist does it |

### Easy to get wrong

- **Another disk:** a file can't be moved there, only copied. Not on the window's thread. It is copied when everything has arrived, so you don't see it there before that.
- **The name can be taken while it downloads.** Look for a free one when moving, in a way that fails instead of replacing.
- **A crash leaves unfinished files.** Empty `unfinished-downloads/` at the start and when quitting. Quitting also deletes a `report.pdf.download`, but after a crash it stays, as in other browsers.
- **A tab that was only opened for a download** closes, as today. The dialog must stay.

### Tests

- **The checklist:** the step `download_a_file` changes, because it now asks. New steps: replace a file, cancel the dialog, cancel a running download, the list opens when a download starts, open it with the button, find a download in it after a restart, and a mod that chooses a folder.
- **With the fake web engine:** each of those steps, the folders that are refused, and no answer from any mod.
- **In `tests/site_mods_in_webkit.rs`:** a test can't press a button in the real dialog. So a data mod answers with a folder, in the page that is already open.

## Not now

Pause and resume, starting a download from a mod, a mod that changes the file name, a warning when you quit during a download, and "Download Linked File" in the right-click menu.

## Decisions

**Decided on 14 December 2026:**

- A mod decides where files go and remembers them, with `saveItem`. Not `core.db`.
- The shipped mod always asks.
- The list is a floating panel at the top right.
- It opens by itself when a download starts, and with a download icon in the address bar.
- Cmd+Shift+J opens it too.
- What mods may do stays as it is here. Permissions for mods come later, with a plan of their own.

Nothing is open.
