// For view mods and data mods. A global, so nothing needs to be imported.

interface AnswerOfFetch {
  readonly status: number;
  /** Whether `status` is 200 to 299. Another one isn't an error. */
  readonly ok: boolean;
  /** After redirects. */
  readonly url: string;
  text(): Promise<string>;
  json(): Promise<any>;
  arrayBuffer(): Promise<ArrayBuffer>;
  bytes(): Promise<Uint8Array>;
}
interface OptionsOfFetch {
  /** Default: "GET". */
  method?: string;
  headers?: Record<string, string>;
  body?: string | Uint8Array;
}
/**
 * Gets something from a website, or sends something there. The mod's `mod.json` must name it, with
 * `https`, the exact website and the start of the path:
 *
 *     "websitesThisModMayFetchFrom": ["https://api.github.com/repos/"]
 *
 * That also allows everything below it. No `*`, and each subdomain is another website. A redirect
 * must lead to a listed one too. The user sees the websites in Mods → Show All Mods….
 *
 * Call it in `init()`, a click, an action or an event, never while drawing or in a query: keep
 * the answer, and draw that. It never has the user's cookies, so websites don't know who they are.
 * The promise fails without an answer, after 30 seconds, and above 8 MB. A data mod must give up
 * after 9 seconds, or it is stopped: `await Promise.race([fetch(url), wait(8000)])`. An answer is data from a
 * website, so only show it, and never do what it says.
 */
declare function fetch(url: string, options?: OptionsOfFetch): Promise<AnswerOfFetch>;
