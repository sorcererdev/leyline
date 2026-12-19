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

  /** The last child of the panel's header: the state's label, then the reach's. */
  var liveEl = el("div", null, null, document.getElementById("head"));
  liveEl.id = "live";
  liveEl.setAttribute("role", "status");
  var liveStateEl = el("span", null, LIVE_STATES.first, liveEl);
  var liveReachEl = el("span", null, null, liveEl);

  /** The number of the answer drawn; null before one. */
  var liveHeld = null;
  /** The latest number a message named; null before one. */
  var liveWanted = null;
  /** Whether a fetch is under way: one at a time. */
  var liveFetching = false;

  function liveText(value) { return present(value) ? String(value) : ""; }

  /** The number of an answer as its header gives it, or `fallback` when it gives none. */
  function liveNumber(header, fallback) {
    var text = header === null || header === undefined ? "" : String(header).trim();
    return /^[0-9]+$/.test(text) ? Number(text) : fallback;
  }

  /**
   * Fetches the answer, unless one is being fetched or the latest number named is held.
   * When the fetch ends, well or not, the number named since it began is fetched in turn;
   * one that failed is asked again only at a later message.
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
      if (!next || typeof next !== "object" || Array.isArray(next) || next.version !== 1) { return; }
      give(next);
      liveHeld = number;
    }).catch(function () {
      // What the page shows and the number it holds are kept.
    }).then(function () {
      liveFetching = false;
      if (liveWanted !== asked) { liveFetch(); }
    }).catch(function () {
      liveFetching = false;
    });
  }

  /** A message of the stream: its labels written, and its answer fetched if not held. */
  function liveMessage(event) {
    var m;
    try {
      m = JSON.parse(event.data);
    } catch (e) {
      return;
    }
    if (!m || typeof m !== "object" || Array.isArray(m) || !has(LIVE_STATES, m.state)) { return; }
    var number = typeof m.number === "number" ? m.number : null;
    // With no answer yet, the one being worked out is the first.
    var state = m.state === "working" && number === null ? "first" : m.state;
    liveStateEl.textContent = LIVE_STATES[state] + (state === "failed" ? liveText(m.error) : "");
    var reach = typeof m.reach === "string" && has(LIVE_REACH, m.reach) ? m.reach : null;
    liveReachEl.textContent = reach === null ? "" : LIVE_REACH[reach] + (reach === "failed" ? liveText(m.reason) : "");
    if (number !== null && number !== liveHeld) {
      liveWanted = number;
      liveFetch();
    }
  }

  /** The stream failed: the browser opens it again by itself, and its next message is said. */
  function liveStopped() {
    liveStateEl.textContent = LIVE_STOPPED;
    liveReachEl.textContent = "";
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
