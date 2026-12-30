// Keeps the console lines, uncaught errors and rejected promises of a page, for an agent that
// has full page access for debugging. It runs in the page's own world, in the top frame, before
// the page's own scripts, only in a tab with that access, and only at its sites. The page can
// change all of it, which is fine: what comes out is text of the page anyway.
((sites) => {
  if (window !== top || !sites.includes(location.origin)) return;
  const NAME_OF_THE_WAY_IN = "__describeConsoleLinesOfPage";
  if (Object.hasOwn(globalThis, NAME_OF_THE_WAY_IN)) return;
  const MOST_LINES = 200;
  const MOST_CHARACTERS = 2_000;

  let lines = [];
  const keepLine = (kind, text) => {
    lines.push({ time: new Date().toISOString(), kind, text: text.slice(0, MOST_CHARACTERS) });
    if (lines.length > MOST_LINES) lines.shift();
  };
  const describeError = (error) => `${error.name}: ${error.message}\n${error.stack ?? ""}`.trim();
  const describeValue = (value) => {
    try {
      if (typeof value === "string") return value;
      if (value instanceof Error) return describeError(value);
      if (value instanceof Node) return String(value);
      return JSON.stringify(value) ?? String(value);
    } catch {
      // Such as an object with itself in it.
      return Object.prototype.toString.call(value);
    }
  };

  for (const kind of ["log", "warn", "error"]) {
    const original = console[kind];
    console[kind] = function (...values) {
      keepLine(kind, values.map(describeValue).join(" "));
      return Reflect.apply(original, this, values);
    };
  }
  addEventListener("error", (event) => {
    // Not a picture or a script that couldn't load.
    if (!(event instanceof ErrorEvent)) return;
    const { message, filename, lineno, colno, error } = event;
    const stack = error instanceof Error && error.stack ? `\n${error.stack}` : "";
    keepLine("uncaught error", `${message} (${filename}:${lineno}:${colno})${stack}`);
  }, true);
  addEventListener("unhandledrejection", ({ reason }) => keepLine("rejected promise", describeValue(reason)));

  Object.defineProperty(globalThis, NAME_OF_THE_WAY_IN, {
    value: Object.freeze({
      /** The lines since the last time, oldest first. */
      takeLines: () => {
        const taken = lines;
        lines = [];
        return taken;
      },
    }),
    enumerable: false,
    configurable: false,
    writable: false,
  });
})(SITES);
