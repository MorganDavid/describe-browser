// Finds, colours and scrolls to text, in this frame only. Like the script for icons, it runs
// in a world of its own. It changes nothing in the page: WebKit paints the colours itself.
// The browser calls every frame with the same request. See src/web/text_in_pages.rs.
(() => {
  // Between two blocks, so that the end of one and the start of the next aren't one word.
  // No key gives this character, and `.` in a pattern doesn't match it.
  const SEPARATOR = "\u2029";
  const SPACES = "[\\t-\\r \\u00a0\\u1680\\u2000-\\u200a\\u202f\\u205f\\u3000]+";
  const PART_OF_WORD = "[\\p{L}\\p{N}\\p{M}_]";
  const CHARACTERS_AROUND_A_MATCH = 60;
  // Styles can change without a change in the elements, such as when the mouse moves.
  const MILLISECONDS_TO_KEEP_TEXT = 2000;
  // What is in these is never drawn, or only if they don't work.
  const NEVER_SEARCHED = new Set([
    "audio", "canvas", "datalist", "desc", "head", "iframe", "noscript", "object", "script",
    "select", "style", "template", "textarea", "title", "video",
  ]);

  const id = Math.random().toString(36).slice(2);

  /** Which frame this is: the place of each in its parent, such as "0.2". "" for the page. */
  const findPath = () => {
    const path = [];
    for (let frame = window; frame !== frame.parent; frame = frame.parent) {
      let place = 0;
      while (place < frame.parent.length && frame.parent[place] !== frame) place += 1;
      path.unshift(place);
    }
    return path.join(".");
  };

  // ---- The text ----

  /**
   * All text that you can see. `starts` has where each of `nodes` begins in `text`.
   * @typedef {{ text: string, nodes: Text[], starts: number[], madeAt: number }} PageText
   */
  /** @type {PageText | null} As it was read the last time. */
  let latest = null;
  /**
   * What the last search was in. The page may have changed since, and then its other matches
   * are still the same elements, but not at the same place in the text.
   * @type {PageText | null}
   */
  let searched = null;
  let hasChanged = true;
  const noteChange = () => { hasChanged = true; };
  // Stops after the first change, so that it costs nothing until someone searches again.
  const observer = new MutationObserver(() => {
    noteChange();
    observer.disconnect();
  });
  for (const event of ["load", "toggle", "transitionend", "animationend"]) {
    addEventListener(event, noteChange, true);
  }
  addEventListener("resize", noteChange);

  // Keeps the length, so that places in the text are places in the page.
  const simplify = (text, keepsLines) =>
    text.replace(keepsLines ? /[\t\f\r\u00a0]/g : /[\t\n\f\r\u00a0]/g, " ");

  const readLatest = () => {
    if (!latest || hasChanged || Date.now() - latest.madeAt > MILLISECONDS_TO_KEEP_TEXT) {
      latest = readPage();
    }
    return latest;
  };

  /** @returns {PageText} */
  const readPage = () => {
    const parts = [];
    const nodes = [];
    const starts = [];
    let length = 0;
    let isNewBlock = false;

    const addText = (node, keepsLines) => {
      if (node.data === "") return;
      if (isNewBlock && length > 0) {
        parts.push(SEPARATOR);
        length += 1;
      }
      isNewBlock = false;
      nodes.push(node);
      starts.push(length);
      parts.push(simplify(node.data, keepsLines));
      length += node.data.length;
    };

    const visitChildren = (parent, isVisible, keepsLines) => {
      for (let child = parent.firstChild; child; child = child.nextSibling) {
        visit(child, isVisible, keepsLines);
      }
    };

    const visit = (node, isVisible, keepsLines) => {
      if (node.nodeType === Node.TEXT_NODE) {
        if (isVisible) addText(node, keepsLines);
        return;
      }
      if (node.nodeType !== Node.ELEMENT_NODE || NEVER_SEARCHED.has(node.localName)) return;
      if (node.localName === "br") {
        isNewBlock = true;
        return;
      }
      const style = getComputedStyle(node);
      const { display } = style;
      if (display === "none" || style.contentVisibility === "hidden") return;
      // Text that is only for people who listen to the page is often in a box this small.
      const isOutOfFlow = style.position === "absolute" || style.position === "fixed";
      if (isOutOfFlow && style.overflowX !== "visible"
        && (node.offsetWidth <= 1 || node.offsetHeight <= 1)) return;
      const isBlock = !/^(inline|contents|ruby)/.test(display);
      if (isBlock) isNewBlock = true;
      const isShown = style.visibility === "visible";
      const keeps = style.whiteSpace.startsWith("pre") || style.whiteSpace === "break-spaces";
      if (node.shadowRoot) {
        observer.observe(node.shadowRoot, WHAT_TO_OBSERVE);
        visitChildren(node.shadowRoot, isShown, keeps);
      } else if (node.localName === "slot" && node.assignedNodes().length > 0) {
        for (const child of node.assignedNodes()) visit(child, isShown, keeps);
      } else if (node.localName === "details" && !node.open) {
        const summary = [...node.children].find(({ localName }) => localName === "summary");
        if (summary) visit(summary, isShown, keeps);
      } else {
        visitChildren(node, isShown, keeps);
      }
      if (isBlock) isNewBlock = true;
    };

    const WHAT_TO_OBSERVE = {
      attributes: true, characterData: true, childList: true, subtree: true,
    };
    observer.disconnect();
    observer.observe(document, WHAT_TO_OBSERVE);
    if (document.body) visit(document.body, true, false);
    hasChanged = false;
    return { text: parts.join(""), nodes, starts, madeAt: Date.now() };
  };

  // ---- Finding ----

  const escape = (text) => text.replace(/[\\^$.*+?()[\]{}|/-]/g, "\\$&");

  /** Throws if it is a pattern with a mistake. */
  const makePattern = ({ text, matchCase, wholeWords, ignoreAccents, isPattern }) => {
    let source = text;
    if (ignoreAccents) source = source.normalize("NFD").replace(/\p{M}/gu, "");
    if (!isPattern) {
      const characters = [...source.replace(/\s+/g, " ")].map((character) => {
        if (character === " ") return SPACES;
        // Not every character that is special may be escaped, and no letter may.
        const escaped = character === "-" || character === "/" ? character : escape(character);
        return ignoreAccents ? `${escaped}\\p{M}*` : escaped;
      });
      source = characters.join("");
    }
    const isWord = (character) => new RegExp(PART_OF_WORD, "u").test(character ?? "");
    if (wholeWords) {
      const characters = [...text];
      const before = isPattern || isWord(characters[0]) ? `(?<!${PART_OF_WORD})` : "";
      const after = isPattern || isWord(characters.at(-1)) ? `(?!${PART_OF_WORD})` : "";
      source = `${before}(?:${source})${after}`;
    }
    const flags = matchCase ? "g" : "gi";
    try {
      return new RegExp(source, `${flags}u`);
    } catch (error) {
      // Without `u`, more is allowed, such as "\-". But then whole words can't be told.
      if (!isPattern || wholeWords) throw error;
      return new RegExp(source, flags);
    }
  };

  // Each character that has an accent becomes one without, so that places stay the same.
  const removeAccents = (text) => text.replace(/[^\0-\x7f]/g, (character) => {
    const [first, ...others] = character.normalize("NFD");
    const isOnlyAccents = others.every((other) => /\p{M}/u.test(other));
    return first.length === 1 && others.length > 0 && isOnlyAccents ? first : character;
  });

  /** For reading, not for finding it again. */
  const describeText = (text) =>
    text.replace(/[\s\u2029]+/g, " ").toWellFormed();

  const find = (request) => {
    let pattern;
    try {
      pattern = makePattern(request);
    } catch (error) {
      return { problem: error.message };
    }
    searched = readLatest();
    const { text } = searched;
    const compared = request.ignoreAccents ? removeAccents(text) : text;
    const frame = findPath();
    const matches = [];
    let count = 0;
    for (let match = pattern.exec(compared); match; match = pattern.exec(compared)) {
      const start = match.index;
      const end = start + match[0].length;
      if (end === start) {
        pattern.lastIndex += 1;
        continue;
      }
      count += 1;
      if (matches.length >= request.limit) continue;
      matches.push({
        range: { start, end, text: text.slice(start, end).toWellFormed(), frame },
        before: describeText(text.slice(Math.max(0, start - CHARACTERS_AROUND_A_MATCH), start)),
        after: describeText(text.slice(end, end + CHARACTERS_AROUND_A_MATCH)),
      });
    }
    return { id, frame, count, matches };
  };

  // ---- From ranges to places ----

  /** The parts of elements that a range covers, or `null` if its text isn't there now. */
  const findPlaces = ({ start, end, text }, page) => {
    if (page.text.slice(start, end).toWellFormed() !== text) return null;
    // The last node that begins at `start` or before it.
    let [low, high] = [0, page.starts.length - 1];
    while (low < high) {
      const middle = Math.ceil((low + high) / 2);
      if (page.starts[middle] <= start) low = middle;
      else high = middle - 1;
    }
    const places = [];
    for (let index = low; index < page.nodes.length && page.starts[index] < end; index += 1) {
      const node = page.nodes[index];
      const nodeStart = page.starts[index];
      const from = Math.max(0, start - nodeStart);
      const to = Math.min(node.data.length, end - nodeStart);
      const known = page.text.slice(nodeStart + from, nodeStart + to);
      const now = node.data.slice(from, to);
      // `known` may have kept its lines.
      if (!node.isConnected || simplify(now, false) !== simplify(known, false)) return null;
      if (from < to) places.push({ node, from, to });
    }
    return places.length > 0 ? places : null;
  };

  /** Skips ranges of other frames, and those whose text has gone. */
  const findAllPlaces = (ranges) => {
    const frame = findPath();
    const ours = ranges.filter((range) => (range.frame ?? "") === frame);
    if (ours.length === 0) return [];
    const places = ours.map((range) =>
      (searched && findPlaces(range, searched)) ?? findPlaces(range, readLatest()));
    return places.filter((place) => place !== null);
  };

  // ---- Colouring ----

  /** By whose it is and its name. */
  const highlights = new Map();
  const sheet = new CSSStyleSheet();
  let lastNumber = 0;

  const writeStyles = () => {
    const rules = [...highlights.values()].map(({ cssName, color }) =>
      `::highlight(${cssName}) { background-color: ${color.background}; color: ${color.text}; }`);
    sheet.replaceSync(rules.join("\n"));
  };

  const removeHighlight = (key) => {
    CSS.highlights?.delete(highlights.get(key)?.cssName);
    highlights.delete(key);
  };

  const highlight = ({ owner, name, ranges, color }) => {
    if (!CSS.highlights) return;
    const key = JSON.stringify([owner, name]);
    removeHighlight(key);
    const places = findAllPlaces(ranges).flat();
    if (places.length > 0) {
      lastNumber += 1;
      const cssName = `describe-browser-${lastNumber}`;
      highlights.set(key, { owner, cssName, color });
      const colored = new Highlight();
      const roots = new Set([document]);
      for (const { node, from, to } of places) {
        colored.add(new StaticRange({
          startContainer: node, startOffset: from, endContainer: node, endOffset: to,
        }));
        roots.add(node.getRootNode());
      }
      // The last one is on top.
      colored.priority = lastNumber;
      CSS.highlights.set(cssName, colored);
      for (const root of roots) {
        // The page may have replaced the list.
        if (!root.adoptedStyleSheets.includes(sheet)) root.adoptedStyleSheets.push(sheet);
      }
    }
    writeStyles();
  };

  const removeHighlightsOf = ({ owner }) => {
    for (const [key, known] of [...highlights]) if (known.owner === owner) removeHighlight(key);
    writeStyles();
  };

  const recolor = ({ colors }) => {
    for (const known of highlights.values()) {
      known.color = colors.find(({ name }) => name === known.color.name) ?? known.color;
    }
    writeStyles();
  };

  // ---- Scrolling ----

  const parentOf = (node) => node.assignedSlot ?? node.parentNode ?? node.host ?? null;

  /** By how much to move what is from `start` to `end`. 0 if you can see it already. */
  const distanceToMiddle = (start, end, viewStart, viewEnd, isComfortable) =>
    isComfortable ? 0 : (start + end) / 2 - (viewStart + viewEnd) / 2;

  /** `measure` says where it is on screen now. */
  const scrollIntoView = (node, measure) => {
    for (let parent = parentOf(node); parent; parent = parentOf(parent)) {
      if (parent.nodeType !== Node.ELEMENT_NODE) continue;
      if (parent === document.scrollingElement || parent === document.documentElement) continue;
      const canScroll = parent.scrollHeight > parent.clientHeight
        || parent.scrollWidth > parent.clientWidth;
      if (!canScroll || getComputedStyle(parent).overflowY === "visible") continue;
      const [seen, box] = [measure(), parent.getBoundingClientRect()];
      parent.scrollBy({
        behavior: "instant",
        top: distanceToMiddle(seen.top, seen.bottom, box.top, box.bottom,
          seen.top >= box.top && seen.bottom <= box.bottom),
        left: distanceToMiddle(seen.left, seen.right, box.left, box.right,
          seen.left >= box.left && seen.right <= box.right),
      });
    }
    const seen = measure();
    // Websites often have a bar at the top, over the text.
    const edge = Math.min(120, innerHeight / 5);
    scrollBy({
      behavior: "instant",
      top: distanceToMiddle(seen.top, seen.bottom, 0, innerHeight,
        seen.top >= edge && seen.bottom <= innerHeight - edge),
      left: distanceToMiddle(seen.left, seen.right, 0, innerWidth,
        seen.left >= 0 && seen.right <= innerWidth),
    });
  };

  const scrollToRange = ({ range }) => {
    const path = findPath();
    const wanted = range.frame ?? "";
    if (wanted === path) {
      const [places] = findAllPlaces([range]);
      if (!places) return;
      const { node, from, to } = places[0];
      const place = document.createRange();
      place.setStart(node, from);
      place.setEnd(node, to);
      scrollIntoView(node, () => place.getBoundingClientRect());
      return;
    }
    // It is in a frame of this one, so that frame should be on screen.
    const start = path === "" ? "" : `${path}.`;
    if (!wanted.startsWith(start)) return;
    const child = window[Number(wanted.slice(start.length).split(".")[0])];
    const frame = [...document.querySelectorAll("iframe, frame, object, embed")]
      .find(({ contentWindow }) => child && contentWindow === child);
    if (frame) scrollIntoView(frame, () => frame.getBoundingClientRect());
  };

  globalThis.textInPage = { find, highlight, removeHighlightsOf, recolor, scrollToRange };

  if (window !== parent) {
    const tell = () => window.webkit.messageHandlers.frameOpened.postMessage("");
    tell();
    addEventListener("pageshow", ({ persisted }) => { if (persisted) tell(); });
  }
  // You may come back to this page, and then it should look like any other.
  addEventListener("pagehide", () => {
    for (const key of [...highlights.keys()]) removeHighlight(key);
    latest = null;
    searched = null;
  });
})();
