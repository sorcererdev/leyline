  // ---------------------------------------------------------------------------------
  // 12. The live page: it follows the command's stream of events, fetches each answer it
  //     does not hold and draws it in place (`give`), and says what state it is in. Only
  //     the page's own origin is asked, by relative address, with the page's own query.

  var LIVE_STATES = {
    first: "working out the first answer",
    following: "following the folder",
    working: "a newer answer is being worked out",
    failed: "the last answer could not be made: "
  };
  var LIVE_STOPPED = "no longer following: the command has stopped";
  var LIVE_REACH = {
    "in": "what the edits reach is shown",
    working: "what the edits reach is being worked out",
    failed: "what the edits reach could not be had: "
  };

  /**
   * The first child of the panel's header, so that it stays in view when the header
   * scrolls: one line for the state, then one for what the edits reach.
   */
  var liveHead = document.getElementById("head");
  var liveEl = document.createElement("div");
  liveEl.id = "live";
  liveEl.setAttribute("role", "status");
  liveHead.insertBefore(liveEl, liveHead.firstChild);
  var liveStateEl = el("div", null, LIVE_STATES.first, liveEl);
  var liveReachEl = el("div", null, null, liveEl);

  /** The number of the answer drawn; null before one. */
  var liveHeld = null;
  /** The latest number a message named; null before one. */
  var liveWanted = null;
  /** Whether a fetch is under way: one at a time. */
  var liveFetching = false;
  /** The last message of the stream, read; null before one. */
  var liveLast = null;
  /** Whether the stream failed since its last message. */
  var liveStoppedNow = false;

  function liveText(value) { return present(value) ? String(value) : ""; }

  /** Sets a line's text, only when it differs: a status region may announce a rewrite. */
  function liveWrite(line, text) {
    if (line.textContent !== text) { line.textContent = text; }
  }

  /**
   * Writes the labels from the last message and from what the page holds. While the
   * message names an answer the page does not hold, the page does not say it is current:
   * a state of following or working is said as a newer answer being worked out (the first
   * while none is held), and the reach's line, which speaks of the answer held, is left.
   */
  function liveSay() {
    if (liveStoppedNow || liveLast === null) { return; }
    var m = liveLast;
    var current = m.number === null || m.number === liveHeld;
    var state = m.state;
    if (state === "working" && m.number === null) {
      // With no answer yet, the one being worked out is the first.
      state = "first";
    } else if (!current && (state === "following" || state === "working")) {
      state = liveHeld === null ? "first" : "working";
    }
    liveWrite(liveStateEl, LIVE_STATES[state] + (state === "failed" ? liveText(m.error) : ""));
    if (current) {
      var reach = m.reach;
      liveWrite(liveReachEl, reach === null ? "" : LIVE_REACH[reach] + (reach === "failed" ? liveText(m.reason) : ""));
    }
  }

  /** The number of an answer as its header gives it, or `fallback` when it gives none. */
  function liveNumber(header, fallback) {
    var text = header === null || header === undefined ? "" : String(header).trim();
    return /^[0-9]+$/.test(text) ? Number(text) : fallback;
  }

  /**
   * Fetches the answer, unless one is being fetched or the latest number named is held.
   * When the fetch ends, well or not, the labels are written again, and the number named
   * since it began is fetched in turn; one that failed is asked again only at a later
   * message.
   */
  function liveFetch() {
    if (liveFetching || liveWanted === null || liveWanted === liveHeld) { return; }
    var asked = liveWanted;
    var number = asked;
    liveFetching = true;
    var request;
    try {
      request = fetch("answer" + location.search);
    } catch (e) {
      liveFetching = false;
      return;
    }
    Promise.resolve(request).then(function (response) {
      if (!response || response.status !== 200) { return null; }
      number = liveNumber(response.headers.get("Leyline-Answer"), asked);
      return response.text();
    }).then(function (text) {
      if (text === null || text === undefined) { return; }
      var next = JSON.parse(text);
      // `give` lets be what is no description of version 1, without a word: the same check
      // here, so that the number is not held for a text that was not drawn.
      if (!next || typeof next !== "object" || Array.isArray(next) || next.version !== 1) { return; }
      give(next);
      liveHeld = number;
    }).catch(function () {
      // What the page shows and the number it holds are kept.
    }).then(function () {
      liveFetching = false;
      liveSay();
      if (liveWanted !== asked) { liveFetch(); }
    }).catch(function () {
      liveFetching = false;
    });
  }

  /** A message of the stream: kept, its labels written, its answer fetched if not held. */
  function liveMessage(event) {
    var m;
    try {
      m = JSON.parse(event.data);
    } catch (e) {
      return;
    }
    if (!m || typeof m !== "object" || Array.isArray(m) || !has(LIVE_STATES, m.state)) { return; }
    var number = typeof m.number === "number" ? m.number : null;
    liveLast = {
      state: m.state,
      number: number,
      reach: typeof m.reach === "string" && has(LIVE_REACH, m.reach) ? m.reach : null,
      reason: m.reason,
      error: m.error
    };
    liveStoppedNow = false;
    liveSay();
    if (number !== null && number !== liveHeld) {
      liveWanted = number;
      liveFetch();
    }
  }

  /** The stream failed: the browser opens it again by itself, and its next message is said. */
  function liveStopped() {
    liveStoppedNow = true;
    liveWrite(liveStateEl, LIVE_STOPPED);
    liveWrite(liveReachEl, "");
  }

  try {
    var liveSource = new EventSource("events" + location.search);
    liveSource.addEventListener("message", function (event) {
      try { liveMessage(event); } catch (e) { /* the page keeps following */ }
    });
    liveSource.addEventListener("error", function () {
      try { liveStopped(); } catch (e) { /* the page keeps following */ }
    });
  } catch (e) {
    liveStopped();
  }
