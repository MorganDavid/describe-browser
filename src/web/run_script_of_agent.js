// The body of an async function, with the arguments site, longestWait and longestResult. The
// site is checked in the page, at the moment that the script runs, because the page may have
// moved on since Rust checked it. A page can't change what `location.origin` says.
if (location.origin !== site) return "MOVED";
const runScriptOfAgent = async function () {
SCRIPT_OF_AGENT
};
const describeProblem = (problem) => ({
  message: String(problem instanceof Error ? `${problem.name}: ${problem.message}` : problem).slice(0, 4_000),
  stack: String(problem instanceof Error ? problem.stack ?? "" : "").slice(0, 4_000),
});
const runToTheEnd = async () => {
  try {
    const result = JSON.stringify(await Reflect.apply(runScriptOfAgent, globalThis, [])) ?? "null";
    return result.length > Number(longestResult) ? { how: "returnedTooMuch" } : { how: "returned", result };
  } catch (problem) {
    return { how: "threw", ...describeProblem(problem) };
  }
};
let timer;
const waitTooLong = new Promise((resolve) => {
  timer = setTimeout(() => resolve({ how: "tookTooLong" }), Number(longestWait));
});
const outcome = await Promise.race([runToTheEnd(), waitTooLong]);
clearTimeout(timer);
return JSON.stringify({
  outcome,
  address: location.href,
  lines: globalThis.__describeConsoleLinesOfPage?.takeLines() ?? null,
});
