// Runs beside a copy of every data mod, and hands its functions their requests.
// The mod's author never sees this. `src/core_api_for_mods/core_data.rs` is the
// other side of it.

import * as dataModFile from "ENTRY_OF_THE_DATA_MOD";
import {
  answerWithError,
  answerWithResult,
  offerFunctions,
  setIsInQuery,
  waitForRequest,
} from "core/run-data-mod";

// gpui-shell wants a view. This one is in no place, so it never draws.
export default class DataModStarter {
  init() {
    const functions = readDefaultExport();
    offerFunctions(Object.keys(functions.queries), Object.keys(functions.actions));
    serveRequests(functions);
  }
}

function readDefaultExport() {
  const dataMod = dataModFile.default;
  if (!isPlainObject(dataMod)) {
    throw new Error("a data mod must `export default` an object, such as { queries: {}, actions: {} }");
  }
  const { queries = {}, actions = {}, ...others } = dataMod;
  const unknown = Object.keys(others);
  if (unknown.length > 0) {
    throw new Error(`a data mod has only "queries" and "actions", not "${unknown.join('", "')}"`);
  }
  for (const [group, functions] of Object.entries({ queries, actions })) {
    if (!isPlainObject(functions)) throw new Error(`"${group}" must be an object`);
    for (const [name, value] of Object.entries(functions)) {
      if (typeof value !== "function") throw new Error(`"${name}" in "${group}" must be a function`);
    }
  }
  return { queries, actions };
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
    answerWithResult(request.id, await run(functions, request));
  } catch (error) {
    answerWithError(request.id, describeError(error));
  }
}

function run(functions, request) {
  // Without arguments, so that `(options = {}) => …` works.
  const given = request.arguments === null ? [] : [request.arguments];
  if (!request.isQuery) return functions.actions[request.name](...given);
  setIsInQuery(true);
  try {
    return functions.queries[request.name](...given);
  } finally {
    setIsInQuery(false);
  }
}

function describeError(error) {
  if (!(error instanceof Error)) return `it threw ${String(error)}, which isn't an Error`;
  const name = error.name === "Error" ? "" : `${error.name}: `;
  return `${name}${error.message}\n${error.stack ?? ""}`.trimEnd();
}
