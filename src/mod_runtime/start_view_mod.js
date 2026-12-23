// Runs beside a copy of every view mod, and hands its actions their requests. It also lets the
// browser know when a popover of the mod is open. The mod's author never sees this.
// `actions_of_views.rs` and `open_popovers.rs` in `src/mod_runtime/` are the other side of it.

import * as viewModFile from "ENTRY_OF_THE_MOD";
import { HoverCard, Popover, Popup } from "gpui-base";
import {
  answerWithError,
  answerWithResult,
  NotesThatItIsDrawn,
  offerActions,
  waitForRequest,
} from "core/run-view-mod";

// `Select` and the like show what they open in a `Popup`. All mods share these three, so only the
// first mod changes them. Each element still notes it for the mod that makes it.
for (const component of [HoverCard, Popover, Popup]) {
  if (component.notesThatItIsOpen) continue;
  component.notesThatItIsOpen = true;
  const makeNew = component.new;
  component.new = (...given) => {
    const popover = makeNew(...given);
    const setContent = popover.content;
    popover.content = (content) => {
      // The library says what is wrong with anything that isn't an element.
      const isElement = typeof content?.__id === "number";
      const given = isElement ? NotesThatItIsDrawn.new("popover").child(content) : content;
      return setContent.call(popover, given);
    };
    return popover;
  };
}

const ViewMod = viewModFile.default;
if (typeof ViewMod !== "function") {
  throw new Error("a view mod must `export default` a class that extends View");
}

export default class ViewModStarter extends ViewMod {
  init(props, cx) {
    super.init?.(props, cx);
    const actions = readActions(this);
    const names = Object.keys(actions);
    // The second are those whose first argument has no default value.
    offerActions(names, names.filter((name) => actions[name].length > 0));
    if (names.length > 0) serveRequests(actions, cx);
  }
}

function readActions({ actions = {} }) {
  if (typeof actions !== "object" || actions === null || Array.isArray(actions)) {
    throw new Error('"actions" must be an object, such as { showSearch: () => { … } }');
  }
  for (const [name, action] of Object.entries(actions)) {
    if (typeof action !== "function") throw new Error(`"${name}" in "actions" must be a function`);
  }
  return actions;
}

async function serveRequests(actions, cx) {
  const request = await waitForRequest();
  // Before running this one, because it may never end.
  serveRequests(actions, cx);
  try {
    // Without arguments, so that `(options = {}) => …` works.
    const given = JSON.parse(request.arguments);
    await actions[request.name](...(given === null ? [] : [given]));
    answerWithResult(request.id);
  } catch (error) {
    answerWithError(request.id, describeError(error));
  }
  // It may have changed what the view shows.
  cx.notify();
}

function describeError(error) {
  if (!(error instanceof Error)) return `it threw ${String(error)}, which isn't an Error`;
  const name = error.name === "Error" ? "" : `${error.name}: `;
  return `${name}${error.message}\n${error.stack ?? ""}`.trimEnd();
}
