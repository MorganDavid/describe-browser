declare module "core/downloads" {
  // The functions are for view mods only. A data mod hears of downloads with
  // `download.onStart`, `download.onFinish` and `download.onFail`.

  /** One file that is being downloaded, or was. */
  export interface Download {
    /** Only for this run of the browser, so don't save it. */
    readonly id: string;
    /** Where it came from. That tab may have closed. */
    readonly tabId: string;
    /** It comes from a website, so only show it as text. */
    readonly fileName: string;
    /**
     * The full path, where it is when it is complete. Until then it can still get a number,
     * and the unfinished file beside it ends in `.download`.
     */
    readonly file: string;
    /** A `data:` address ends after its comma, without the file that is in it. */
    readonly url: string;
    /** Its size, or `null` if the website doesn't say. */
    readonly bytes: number | null;
    /** Milliseconds, like `Date.now()`. */
    readonly startedAt: number;
  }

  export interface RunningDownload extends Download {
    /** How much has arrived. It can be more than `bytes`, if the website was wrong. */
    readonly receivedBytes: number;
  }

  /**
   * Those that run now, in the order they began. One that waits for you in the save dialog
   * isn't in there. Your view draws again by itself when this changes, at most twice a second.
   */
  export function getRunningDownloads(): readonly RunningDownload[];
  /**
   * Stops it and deletes what was there. Nothing happens if it has ended. Not while drawing.
   */
  export function cancelDownload(id: string): void;
  /**
   * Opens Finder with the file selected. It is an error if the file has gone. Not while
   * drawing. Nothing can open a file, because that could run a program.
   */
  export function showFileInFinder(file: string): void;
}
