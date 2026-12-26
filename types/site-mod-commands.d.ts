// For the background code of a site mod whose mod.json has "commandsOnThisMac", such as
// { "openInZed": "zed" }. Only that code can ask: not its content scripts, and not websites.
// A content script sends a click to it with browser.runtime.sendMessage.
//
// The first time, the user sees a dialog with the whole path of the program's own file, after
// every link: Allow Until Quit, Allow for 5 Minutes, or Don't Allow. After Don't Allow, the
// command is refused without asking until the browser quits. A changed or replaced file is
// asked about again. Every restart of the browser forgets what they chose. Only the user can
// allow a command. Never try to allow one yourself.
//
// A name such as "zed" is looked up in the PATH of the user's login shell, which comes from
// ~/.zprofile or ~/.zshenv, not ~/.zshrc. A program in the setup folder never runs.

/** What the mod sends: a name from "commandsOnThisMac", and the arguments. */
interface CommandOfSiteMod {
  command: string;
  /**
   * Each reaches the program as it is, as one argument. No shell runs them, so `;`, `$(…)`,
   * quotes and spaces are only letters. The browser doesn't check them: that is the mod's job.
   */
  arguments?: string[];
}

/**
 * What came back once the program ended. It runs in the user's home folder, with the
 * environment of their login shell and no input, and is stopped after 10 seconds, or when
 * the browser quits. Each of stdout and stderr keeps up to 1 MB, and bytes that aren't text
 * are replaced.
 */
interface FinishedCommandOfSiteMod {
  /** `null` if a signal ended it. */
  exitCode: number | null;
  stdout: string;
  stderr: string;
}

declare namespace browser.runtime {
  /**
   * Runs a command of this mod. The promise fails with a reason if it isn't declared, the user
   * didn't allow it, the program wasn't found or is in the setup folder, its file changed after
   * the user was asked, or it took longer than 10 seconds. It also fails
   * unless the tab on screen, in the window in front, is on a site of this mod: ask only after
   * a click.
   */
  function sendNativeMessage(
    application: "describe",
    message: CommandOfSiteMod,
  ): Promise<FinishedCommandOfSiteMod>;
}
