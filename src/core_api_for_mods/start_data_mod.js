// Runs beside a copy of every data mod, and hands its functions their requests.
// The mod's author never sees this. `src/core_api_for_mods/core_data.rs` is the
// other side of it.

import * as dataModFile from "ENTRY_OF_THE_MOD";
import {
  answerWithError,
  answerWithResult,
  getNamesOfDecisions,
  getNamesOfEvents,
  offerFunctions,
  setWhatOnlyReads,
  waitForRequest,
} from "core/run-data-mod";

// gpui-shell wants a view. This one is in no panel, so it never draws.
export default class DataModStarter {
  init() {
    const functions = readDefaultExport();
    const { queries, actions, events, decisions } = functions;
    offerFunctions(
      Object.keys(queries), Object.keys(actions), Object.keys(events), Object.keys(decisions),
      // Those whose first argument has no default value.
      Object.keys(actions).filter((name) => actions[name].length > 0),
    );
    serveRequests(functions);
  }
}

function readDefaultExport() {
  const dataMod = dataModFile.default;
  if (!isPlainObject(dataMod)) {
    throw new Error("a data mod must `export default` an object, such as { queries: {}, actions: {} }");
  }
  const { queries = {}, actions = {}, events = {}, decisions = {}, ...others } = dataMod;
  const unknown = Object.keys(others);
  if (unknown.length > 0) {
    throw new Error(`a data mod has only "queries", "actions", "events" and "decisions", not "${unknown.join('", "')}"`);
  }
  for (const [group, functions] of Object.entries({ queries, actions, events, decisions })) {
    if (!isPlainObject(functions)) throw new Error(`"${group}" must be an object`);
    for (const [name, value] of Object.entries(functions)) {
      if (typeof value !== "function") throw new Error(`"${name}" in "${group}" must be a function`);
    }
  }
  refuseUnknownNames("event", events, getNamesOfEvents());
  refuseUnknownNames("decision", decisions, getNamesOfDecisions());
  return { queries, actions, events, decisions };
}

function refuseUnknownNames(kind, functions, known) {
  for (const name of Object.keys(functions)) {
    if (!known.includes(name)) {
      throw new Error(`there is no ${kind} "${name}". The ${kind}s are: ${known.join(", ")}`);
    }
  }
}

function isPlainObject(value) {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

async function serveRequests(functions) {
  const request = await waitForRequest();
  // Before running this one. If it never ends, it is stopped in a way that no code
  // here can notice, and the next must still be served.
  serveRequests(functions);
  try {
    const result = await runRequest(functions, request);
    // Nobody uses what an event returns, so it may be anything.
    answerWithResult(request.id, request.group === "events" ? null : result);
  } catch (error) {
    answerWithError(request.id, describeError(error));
  }
}

function runRequest(functions, request) {
  // Without arguments, so that `(options = {}) => …` works.
  const given = request.arguments === null ? [] : [request.arguments];
  const run = () => functions[request.group][request.name](...given);
  if (request.group === "actions" || request.group === "events") return run();
  setWhatOnlyReads(request.group);
  try {
    return run();
  } finally {
    setWhatOnlyReads(null);
  }
}

function describeError(error) {
  if (!(error instanceof Error)) return `it threw ${String(error)}, which isn't an Error`;
  const name = error.name === "Error" ? "" : `${error.name}: `;
  return `${name}${error.message}\n${error.stack ?? ""}`.trimEnd();
}
