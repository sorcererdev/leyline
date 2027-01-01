// Runs the script of one page of the city under node, with stand-ins for what a browser
// gives it, and writes down what it saw.
//
//     node page_script.js < page.html
//
// It reads one whole page on standard input and writes one JSON report on standard
// output. It exits 0 whenever it wrote a report, whether the page ran or threw; it exits
// non-zero only when it could not report at all (no input, or a page with no
// description element or no script). It decides nothing about what is right: the test
// (`page_script.rs`) compares the report with the description.
//
//     node page_script.js STEP < given.json
//
// With the name of one of the steps that give the page a description (`GIVE_STEPS`),
// standard input is instead one JSON object: `page`, the whole page; `give`, the list of
// descriptions the step gives it; and `args`, what else the step reads. The page is then
// booted and that one step run.
//
// Only what node ships is used (`fs`, `vm`), nothing newer than node 18.

"use strict";

const fs = require("fs");
const vm = require("vm");

/** Ends the run without a report. */
function cannotReport(why) {
  process.stderr.write("page_script.js: " + why + "\n");
  process.exit(2);
}

function has(object, key) { return Object.prototype.hasOwnProperty.call(object, key); }

// -------------------------------------------------------------------------------------
// 1. The page, read as a browser reads it.

/** The elements whose text is raw: it ends at the first `</tag`, letters in either case. */
const RAW_TEXT = new Set(["script", "style", "textarea", "title"]);

/** The attributes of a start tag, from the text between its name and its `>`. */
function attributes(text) {
  const found = new Map();
  const re = /([^\s"'>\/=]+)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'=<>`]+)))?/g;
  let m;
  while ((m = re.exec(text)) !== null) {
    const name = m[1].toLowerCase();
    if (found.has(name)) { continue; }
    let value = "";
    if (m[2] !== undefined) { value = m[2]; }
    else if (m[3] !== undefined) { value = m[3]; }
    else if (m[4] !== undefined) { value = m[4]; }
    found.set(name, value);
  }
  return found;
}

/**
 * Every element of the markup, in order: its tag, its attributes and, for an element
 * whose text is raw, its text.
 */
function scan(html) {
  const elements = [];
  const lower = html.toLowerCase();
  let at = 0;
  for (;;) {
    const open = html.indexOf("<", at);
    if (open < 0) { break; }
    if (html.startsWith("<!--", open)) {
      const end = html.indexOf("-->", open + 4);
      at = end < 0 ? html.length : end + 3;
      continue;
    }
    if (html.startsWith("<!", open) || html.startsWith("</", open) || html.startsWith("<?", open)) {
      const end = html.indexOf(">", open);
      at = end < 0 ? html.length : end + 1;
      continue;
    }
    const name = /^<([a-zA-Z][^\s\/>]*)/.exec(html.slice(open, open + 256));
    if (!name) { at = open + 1; continue; }
    // The end of the start tag: the first `>` outside a quoted value.
    let i = open + name[0].length;
    let quote = null;
    for (; i < html.length; i++) {
      const c = html[i];
      if (quote) { if (c === quote) { quote = null; } }
      else if (c === "\"" || c === "'") { quote = c; }
      else if (c === ">") { break; }
    }
    const tag = name[1].toLowerCase();
    const element = {
      tag: tag, attrs: attributes(html.slice(open + name[0].length, i)), text: null, at: open
    };
    elements.push(element);
    at = i + 1;
    if (RAW_TEXT.has(tag)) {
      const close = lower.indexOf("</" + tag, at);
      const end = close < 0 ? html.length : close;
      element.text = html.slice(at, end);
      at = end;
    }
  }
  return elements;
}

/** The custom properties (`--name: value;`) of a block of declarations, into `into`. */
function customProperties(block, into) {
  const re = /--([A-Za-z0-9_-]+)\s*:\s*([^;}]*)/g;
  let m;
  while ((m = re.exec(block)) !== null) { into.set("--" + m[1], m[2].trim()); }
}

/** The text between the `{` at `open` and the `}` that closes it, and where that ends. */
function braced(text, open) {
  let depth = 0;
  for (let i = open; i < text.length; i++) {
    if (text[i] === "{") { depth++; }
    else if (text[i] === "}") {
      depth--;
      if (depth === 0) { return { body: text.slice(open + 1, i), end: i + 1 }; }
    }
  }
  return { body: text.slice(open + 1), end: text.length };
}

/**
 * The colours of the style sheets: the custom properties of the `:root` block, and of
 * the `:root` block inside `@media (prefers-color-scheme: dark)`.
 */
function colours(sheets) {
  const light = new Map();
  const dark = new Map();
  sheets.forEach(function (sheet) {
    const css = sheet.replace(/\/\*[\s\S]*?\*\//g, "");
    let at = 0;
    while (at < css.length) {
      const brace = css.indexOf("{", at);
      if (brace < 0) { break; }
      const prelude = css.slice(at, brace).trim();
      const block = braced(css, brace);
      if (prelude === ":root") {
        customProperties(block.body, light);
      } else if (/^@media\s*\(\s*prefers-color-scheme\s*:\s*dark\s*\)$/.test(prelude)) {
        const inner = /:root\s*\{/.exec(block.body);
        if (inner) {
          customProperties(braced(block.body, inner.index + inner[0].length - 1).body, dark);
        }
      }
      at = block.end;
    }
  });
  return { light: light, dark: dark };
}

const input = fs.readFileSync(0, "utf8");
if (input.length === 0) { cannotReport("no input"); }
/** The step that gives, when one is named; null for the whole run of the steps. */
const giveStep = process.argv.length > 2 ? process.argv[2] : null;
let given = { page: input, give: [], args: {} };
if (giveStep !== null) {
  try { given = JSON.parse(input); } catch (e) { cannotReport("the input of " + giveStep + " is not JSON"); }
}
const html = given.page;
if (typeof html !== "string" || html.length === 0) { cannotReport("no page"); }
const markup = scan(html);
const descriptionElement = markup.find(function (e) { return e.attrs.get("id") === "city-description"; });
if (!descriptionElement) { cannotReport("the page has no element with id city-description"); }
const scripts = markup.filter(function (e) { return e.tag === "script" && !e.attrs.has("type"); });
if (scripts.length === 0) { cannotReport("the page has no script"); }
const sheet = colours(markup
  .filter(function (e) { return e.tag === "style"; })
  .map(function (e) { return e.text; }));

// -------------------------------------------------------------------------------------
// 2. The stand-ins: only what a browser gives.

let scheme = "light";
let box = { width: 1200, height: 800 };
/** The element that has the keyboard's focus, or null. */
let focused = null;
const undeclared = [];
const consoleLines = [];

/** The timers and frames, queued; the harness runs them itself (`settle`). */
const queue = [];
let nextHandle = 1;
function enqueue(kind, fn, args) {
  const handle = nextHandle++;
  queue.push({ handle: handle, kind: kind, fn: fn, args: args });
  return handle;
}
function dequeue(handle) {
  const i = queue.findIndex(function (q) { return q.handle === handle; });
  if (i >= 0) { queue.splice(i, 1); }
}

/** The listeners of one target, by type, in the order they were added. */
function listeners() {
  const all = new Map();
  return {
    add: function (type, fn) {
      if (typeof fn !== "function" && !(fn && typeof fn.handleEvent === "function")) { return; }
      if (!all.has(type)) { all.set(type, []); }
      const list = all.get(type);
      if (list.indexOf(fn) < 0) { list.push(fn); }
    },
    remove: function (type, fn) {
      const list = all.get(type);
      if (list && list.indexOf(fn) >= 0) { list.splice(list.indexOf(fn), 1); }
    },
    of: function (type) { return (all.get(type) || []).slice(); }
  };
}
/** Calls every listener of `event.type` on `target`. Errors are not caught here. */
function dispatch(target, event) {
  event.currentTarget = target;
  if (!event.target) { event.target = target; }
  target.__listeners.of(event.type).forEach(function (fn) {
    if (typeof fn === "function") { fn.call(target, event); } else { fn.handleEvent(event); }
  });
}
function makeEvent(type, fields) {
  const event = {
    type: type,
    target: null,
    defaultPrevented: false,
    preventDefault: function () { event.defaultPrevented = true; },
    stopPropagation: function () {},
    stopImmediatePropagation: function () {}
  };
  Object.keys(fields || {}).forEach(function (k) { event[k] = fields[k]; });
  return event;
}

/** The methods of the real two-dimensional context, the whole standard set. */
const CONTEXT_METHODS = [
  // state
  "save", "restore", "reset", "isContextLost", "getContextAttributes",
  // transformations
  "scale", "rotate", "translate", "transform", "getTransform", "setTransform", "resetTransform",
  // fill and stroke styles
  "createLinearGradient", "createRadialGradient", "createConicGradient", "createPattern",
  // rectangles
  "clearRect", "fillRect", "strokeRect",
  // drawing paths
  "beginPath", "fill", "stroke", "clip", "isPointInPath", "isPointInStroke",
  "drawFocusIfNeeded",
  // text
  "fillText", "strokeText", "measureText",
  // images and pixels
  "drawImage", "createImageData", "getImageData", "putImageData",
  // line styles
  "setLineDash", "getLineDash",
  // paths
  "closePath", "moveTo", "lineTo", "quadraticCurveTo", "bezierCurveTo", "arcTo", "rect",
  "roundRect", "arc", "ellipse"
];
/** The attributes of the real context, with their first values. */
const CONTEXT_PROPERTIES = {
  globalAlpha: 1, globalCompositeOperation: "source-over",
  imageSmoothingEnabled: true, imageSmoothingQuality: "low",
  strokeStyle: "#000000", fillStyle: "#000000",
  shadowOffsetX: 0, shadowOffsetY: 0, shadowBlur: 0, shadowColor: "rgba(0, 0, 0, 0)",
  filter: "none",
  lineWidth: 1, lineCap: "butt", lineJoin: "miter", miterLimit: 10, lineDashOffset: 0,
  font: "10px sans-serif", textAlign: "start", textBaseline: "alphabetic", direction: "inherit",
  letterSpacing: "0px", fontKerning: "auto", fontStretch: "normal", fontVariantCaps: "normal",
  textRendering: "auto", wordSpacing: "0px"
};

/** `DOMMatrix`, enough to be made from six numbers and handed to `setTransform`. */
class DOMMatrix {
  constructor(init) {
    const v = Array.isArray(init) && init.length === 6 ? init : [1, 0, 0, 1, 0, 0];
    this.a = v[0]; this.b = v[1]; this.c = v[2]; this.d = v[3]; this.e = v[4]; this.f = v[5];
  }
}

function makeContext(canvas) {
  const counts = { total: 0 };
  // The text of each `fillText`, in order.
  const texts = [];
  const ctx = { canvas: canvas };
  Object.keys(CONTEXT_PROPERTIES).forEach(function (k) { ctx[k] = CONTEXT_PROPERTIES[k]; });
  function gradient() { return { addColorStop: function () {} }; }
  function pixels(w, h) {
    return { width: w, height: h, data: new Uint8ClampedArray(Math.max(0, w * h * 4)) };
  }
  const answers = {
    isContextLost: function () { return false; },
    getContextAttributes: function () {
      return { alpha: true, desynchronized: false, colorSpace: "srgb", willReadFrequently: false };
    },
    getTransform: function () { return new DOMMatrix(); },
    createLinearGradient: gradient,
    createRadialGradient: gradient,
    createConicGradient: gradient,
    createPattern: function () { return { setTransform: function () {} }; },
    isPointInPath: function () { return false; },
    isPointInStroke: function () { return false; },
    measureText: function (text) {
      const px = /(\d+(?:\.\d+)?)px/.exec(String(ctx.font));
      const size = px ? Number(px[1]) : 10;
      const width = String(text).length * size * 0.6;
      return {
        width: width,
        actualBoundingBoxLeft: 0, actualBoundingBoxRight: width,
        actualBoundingBoxAscent: size * 0.8, actualBoundingBoxDescent: size * 0.2,
        fontBoundingBoxAscent: size * 0.8, fontBoundingBoxDescent: size * 0.2
      };
    },
    createImageData: function (w, h) { return pixels(w, h); },
    getImageData: function (x, y, w, h) { return pixels(w, h); },
    getLineDash: function () { return []; }
  };
  CONTEXT_METHODS.forEach(function (name) {
    ctx[name] = function () {
      counts.total++;
      if (name === "fillText") { texts.push(String(arguments[0])); }
      counts[name] = (counts[name] || 0) + 1;
      return has(answers, name) ? answers[name].apply(null, arguments) : undefined;
    };
  });
  return { ctx: ctx, counts: counts, texts: texts };
}

/**
 * An inline style: what the script sets on it as a property is kept as it is, and a
 * custom property is set and read with `setProperty` and `getPropertyValue`.
 */
function inlineStyle() {
  const style = {};
  Object.defineProperties(style, {
    setProperty: { value: function (name, value) { style[String(name)] = String(value); } },
    getPropertyValue: {
      value: function (name) { return has(style, String(name)) ? style[String(name)] : ""; }
    },
    removeProperty: { value: function (name) { delete style[String(name)]; } }
  });
  return style;
}

function textNode(data) {
  return { nodeType: 3, data: String(data), parentNode: null, get textContent() { return this.data; } };
}

/** A selector of a tag, a class, or a tag and one class: `button`, `.entry`, `button.entry`. */
function simpleSelector(selector) {
  const m = /^([a-zA-Z][a-zA-Z0-9-]*)?(?:\.([A-Za-z0-9_-]+))?$/.exec(String(selector).trim());
  if (!m || (!m[1] && !m[2])) { throw new Error("the stand-in cannot read the selector " + selector); }
  return function (e) {
    if (e.nodeType !== 1) { return false; }
    if (m[1] && e.tagName !== m[1].toUpperCase()) { return false; }
    if (m[2] && !e.classList.contains(m[2])) { return false; }
    return true;
  };
}

class Element {
  constructor(tag, attrs) {
    this.nodeType = tag === "#fragment" ? 11 : 1;
    this.tagName = tag.toUpperCase();
    this.localName = tag;
    this.childNodes = [];
    this.parentNode = null;
    this.__attrs = new Map();
    this.__classes = [];
    this.__listeners = listeners();
    this.hidden = false;
    this.type = "";
    // How many times its text was set through `textContent`.
    this.__writes = 0;
    // The inline style: what the script sets on it, kept and read back.
    this.style = inlineStyle();
    const self = this;
    if (attrs) {
      attrs.forEach(function (v, k) { self.setAttribute(k, v); });
      if (attrs.has("type")) { this.type = attrs.get("type"); }
    }
  }
  get id() { return this.getAttribute("id") || ""; }
  set id(value) { this.setAttribute("id", value); }
  get className() { return this.__classes.join(" "); }
  set className(value) { this.setAttribute("class", value); }
  get classList() {
    const self = this;
    function sync() { self.__attrs.set("class", self.__classes.join(" ")); }
    const list = {
      add: function () {
        Array.prototype.forEach.call(arguments, function (c) {
          if (self.__classes.indexOf(c) < 0) { self.__classes.push(c); }
        });
        sync();
      },
      remove: function () {
        Array.prototype.forEach.call(arguments, function (c) {
          const i = self.__classes.indexOf(c);
          if (i >= 0) { self.__classes.splice(i, 1); }
        });
        sync();
      },
      toggle: function (c, force) {
        const on = force === undefined ? self.__classes.indexOf(c) < 0 : Boolean(force);
        if (on) { list.add(c); } else { list.remove(c); }
        return on;
      },
      contains: function (c) { return self.__classes.indexOf(c) >= 0; }
    };
    return list;
  }
  get children() { return this.childNodes.filter(function (n) { return n.nodeType === 1; }); }
  get firstChild() { return this.childNodes.length ? this.childNodes[0] : null; }
  get textContent() { return this.childNodes.map(function (n) { return n.textContent; }).join(""); }
  set textContent(value) {
    this.__writes++;
    this.childNodes.forEach(function (n) { n.parentNode = null; });
    const emptied = this.childNodes.length > 0;
    this.childNodes = [];
    if (emptied) { clampScrolls(); }
    const text = value === null || value === undefined ? "" : String(value);
    if (text !== "") {
      const t = textNode(text);
      t.parentNode = this;
      this.childNodes.push(t);
    }
  }
  appendChild(node) {
    if (!node || (node.nodeType !== 1 && node.nodeType !== 3 && node.nodeType !== 11)) {
      throw new TypeError("appendChild: the argument is not a node");
    }
    const self = this;
    if (node.nodeType === 11) {
      const moved = node.childNodes;
      node.childNodes = [];
      moved.forEach(function (n) { n.parentNode = self; self.childNodes.push(n); });
      return node;
    }
    if (node.parentNode) { node.parentNode.removeChild(node); }
    node.parentNode = this;
    this.childNodes.push(node);
    return node;
  }
  insertBefore(node, before) {
    if (before === null || before === undefined) { return this.appendChild(node); }
    const at = this.childNodes.indexOf(before);
    if (at < 0) { throw new Error("NotFoundError: the node before which to insert is not a child of this node"); }
    if (!node || (node.nodeType !== 1 && node.nodeType !== 3)) {
      throw new TypeError("insertBefore: the argument is not a node");
    }
    if (node.parentNode) { node.parentNode.removeChild(node); }
    node.parentNode = this;
    this.childNodes.splice(this.childNodes.indexOf(before), 0, node);
    return node;
  }
  removeChild(node) {
    const i = this.childNodes.indexOf(node);
    if (i < 0) { throw new Error("NotFoundError: the node to be removed is not a child of this node"); }
    this.childNodes.splice(i, 1);
    node.parentNode = null;
    clampScrolls();
    return node;
  }
  setAttribute(name, value) {
    const key = String(name).toLowerCase();
    this.__attrs.set(key, String(value));
    if (key === "class") { this.__classes = String(value).split(/\s+/).filter(Boolean); }
    if (key === "hidden") { this.hidden = true; }
  }
  getAttribute(name) {
    const key = String(name).toLowerCase();
    return this.__attrs.has(key) ? this.__attrs.get(key) : null;
  }
  removeAttribute(name) {
    const key = String(name).toLowerCase();
    this.__attrs.delete(key);
    if (key === "class") { this.__classes = []; }
    if (key === "hidden") { this.hidden = false; }
  }
  addEventListener(type, fn) { this.__listeners.add(type, fn); }
  removeEventListener(type, fn) { this.__listeners.remove(type, fn); }
  closest(selector) {
    const match = simpleSelector(selector);
    for (let e = this; e; e = e.parentNode) { if (match(e)) { return e; } }
    return null;
  }
  scrollIntoView() {}
  focus() { focused = this; }
  blur() { if (focused === this) { focused = null; } }
  setPointerCapture() {}
  releasePointerCapture() {}
  getBoundingClientRect() {
    const measured = this.id === "map" || this.localName === "canvas" && this.id === "canvas";
    const w = measured ? box.width : 0;
    const h = measured ? box.height : 0;
    return { x: 0, y: 0, left: 0, top: 0, width: w, height: h, right: w, bottom: h };
  }
}

/** A canvas: an element with `width`, `height` and a two-dimensional context. */
class Canvas extends Element {
  constructor(attrs) {
    super("canvas", attrs);
    this.width = 300;
    this.height = 150;
    this.__context = null;
  }
  getContext(kind) {
    if (kind !== "2d") { return null; }
    if (!this.__context) { this.__context = makeContext(this); }
    return this.__context.ctx;
  }
  /** How many calls its context has had. */
  get __calls() { return this.__context ? this.__context.counts.total : 0; }
  /** The texts its context has been given to fill, in order. */
  get __texts() { return this.__context ? this.__context.texts : []; }
}

function element(tag, attrs) {
  return tag === "canvas" ? new Canvas(attrs) : new Element(tag, attrs);
}

// The elements of the markup that have an id (the first of each id, as a browser finds
// it), and the `title` element. An element of raw text keeps its text.
const byId = new Map();
let titleElement = null;
markup.forEach(function (m) {
  const id = m.attrs.get("id");
  if (id !== undefined && !byId.has(id)) {
    const e = element(m.tag, m.attrs);
    if (m.text !== null) { e.textContent = m.text; }
    byId.set(id, e);
  }
  if (m.tag === "title" && !titleElement) {
    titleElement = element("title", m.attrs);
    titleElement.textContent = m.text;
  }
});

// The scrolling of the list's box, `#scroll`, as a browser keeps it: its content is every
// element the markup puts inside it, and what was built in them, each 20 pixels high, in a
// box 300 pixels high. `scrollTop` is held within what the content leaves to scroll, and
// held there again whenever something is taken out of the page, as a browser does when
// the content shrinks under the scroll (to 0 when it is emptied).
const SCROLL_BOX = 300;
const ROW = 20;
/** The elements with an id that the markup puts inside the element whose id is `id`. */
function inside(id) {
  const start = markup.findIndex(function (m) { return m.attrs.get("id") === id; });
  if (start < 0) { return []; }
  const tag = markup[start].tag;
  const from = markup[start].at;
  // Its end: the close tag that brings the count of its own tag back to none.
  const re = new RegExp("<(/?)" + tag + "(?=[\\s>])", "gi");
  re.lastIndex = from;
  let depth = 0, end = html.length, m;
  while ((m = re.exec(html)) !== null) {
    depth += m[1] ? -1 : 1;
    if (depth === 0) { end = m.index; break; }
  }
  return markup
    .filter(function (e) { return e.at > from && e.at < end && e.attrs.has("id"); })
    .map(function (e) { return byId.get(e.attrs.get("id")); })
    .filter(function (e, i, all) { return e && all.indexOf(e) === i; });
}
function descendants(e) {
  let n = 0;
  e.children.forEach(function (c) { n += 1 + descendants(c); });
  return n;
}
const scrollers = [];
function makeScroller(e) {
  if (!e) { return; }
  const content = inside(e.id);
  let top = 0;
  function room() {
    let rows = 0;
    content.forEach(function (c) { rows += 1 + descendants(c); });
    return Math.max(0, rows * ROW - SCROLL_BOX);
  }
  Object.defineProperty(e, "scrollTop", {
    get: function () { return top; },
    set: function (value) { top = Math.max(0, Math.min(Number(value) || 0, room())); }
  });
  scrollers.push({ clamp: function () { if (top > 0) { top = Math.min(top, room()); } } });
}
function clampScrolls() { scrollers.forEach(function (s) { s.clamp(); }); }
makeScroller(byId.get("scroll"));
// The panel's header holds, as in the page, the elements the markup puts inside it, so
// that where an element is put among them is seen.
if (byId.has("head")) {
  inside("head").forEach(function (e) { byId.get("head").appendChild(e); });
}

const documentListeners = listeners();
const doc = {
  documentElement: element("html"),
  getElementById: function (id) { return byId.has(String(id)) ? byId.get(String(id)) : null; },
  querySelector: function (selector) {
    if (String(selector).trim() === "title") { return titleElement; }
    throw new Error("the stand-in of querySelector cannot read " + selector);
  },
  createElement: function (tag) { return element(String(tag).toLowerCase()); },
  createDocumentFragment: function () { return new Element("#fragment"); },
  addEventListener: function (type, fn) { documentListeners.add(type, fn); },
  removeEventListener: function (type, fn) { documentListeners.remove(type, fn); },
  get activeElement() { return focused; },
  __listeners: documentListeners
};

const mediaLists = [];
function matchMedia(query) {
  const text = String(query);
  const darkQuery = /prefers-color-scheme\s*:\s*dark/.test(text);
  const list = {
    media: text,
    get matches() { return darkQuery && scheme === "dark"; },
    onchange: null,
    __listeners: listeners(),
    addEventListener: function (type, fn) { list.__listeners.add(type, fn); },
    removeEventListener: function (type, fn) { list.__listeners.remove(type, fn); },
    addListener: function (fn) { list.__listeners.add("change", fn); },
    removeListener: function (fn) { list.__listeners.remove("change", fn); }
  };
  mediaLists.push(list);
  return list;
}

function getComputedStyle() {
  return {
    getPropertyValue: function (name) {
      const key = String(name);
      if (scheme === "dark" && sheet.dark.has(key)) { return sheet.dark.get(key); }
      if (sheet.light.has(key)) { return sheet.light.get(key); }
      if (undeclared.indexOf(key) < 0) { undeclared.push(key); }
      return "";
    }
  };
}

const observers = [];
class ResizeObserver {
  constructor(callback) {
    this.__callback = callback;
    this.__targets = [];
    observers.push(this);
  }
  observe(target) { if (this.__targets.indexOf(target) < 0) { this.__targets.push(target); } }
  unobserve(target) {
    const i = this.__targets.indexOf(target);
    if (i >= 0) { this.__targets.splice(i, 1); }
  }
  disconnect() { this.__targets = []; }
}

function logged() { consoleLines.push(Array.prototype.join.call(arguments, " ")); }

// The stand-ins of the network, driven by the step: a stream the page opens is kept, and
// the step sends it messages and errors; a fetch is kept unanswered until the step answers
// it. Nothing waits on a clock.

/** The query of the page's address, as the step gives it (`args.search`). */
const pageLocation = {
  search: given.args && typeof given.args.search === "string" ? given.args.search : ""
};
/** Every stream the page opened, in order. */
const streams = [];
class EventSource {
  constructor(url) {
    this.url = String(url);
    this.readyState = 0;
    this.onmessage = null;
    this.onerror = null;
    this.onopen = null;
    this.__listeners = listeners();
    this.__closed = false;
    streams.push(this);
  }
  addEventListener(type, fn) { this.__listeners.add(type, fn); }
  removeEventListener(type, fn) { this.__listeners.remove(type, fn); }
  close() { this.__closed = true; this.readyState = 2; }
  /** Delivers `event` to the stream's listeners and to its `on` handler. */
  __deliver(event) {
    dispatch(this, event);
    const handler = this["on" + event.type];
    if (typeof handler === "function") { handler.call(this, event); }
  }
}
/** Every fetch the page made, in order: its address, what it was given, and its answer. */
const fetches = [];
function fetchStandIn(url, options) {
  return new Promise(function (resolve, reject) {
    fetches.push({
      url: String(url), options: options === undefined ? null : options,
      resolve: resolve, reject: reject, answered: false
    });
  });
}
/** A response of `status` whose headers are `headers` and whose body is `body`. */
function responseOf(status, headers, body) {
  const named = new Map();
  Object.keys(headers || {}).forEach(function (k) { named.set(k.toLowerCase(), String(headers[k])); });
  return {
    status: status,
    ok: status >= 200 && status < 300,
    headers: {
      get: function (name) {
        const k = String(name).toLowerCase();
        return named.has(k) ? named.get(k) : null;
      }
    },
    text: function () { return Promise.resolve(String(body)); },
    json: function () { return Promise.resolve().then(function () { return JSON.parse(String(body)); }); }
  };
}

const windowListeners = listeners();
const context = vm.createContext({
  document: doc,
  devicePixelRatio: 2,
  matchMedia: matchMedia,
  getComputedStyle: getComputedStyle,
  addEventListener: function (type, fn) { windowListeners.add(type, fn); },
  removeEventListener: function (type, fn) { windowListeners.remove(type, fn); },
  performance: { now: function () { return performance.now(); } },
  requestAnimationFrame: function (fn) { return enqueue("frame", fn, []); },
  cancelAnimationFrame: function (handle) { dequeue(handle); },
  setTimeout: function (fn) { return enqueue("timer", fn, Array.prototype.slice.call(arguments, 2)); },
  clearTimeout: function (handle) { dequeue(handle); },
  ResizeObserver: ResizeObserver,
  DOMMatrix: DOMMatrix,
  EventSource: EventSource,
  fetch: fetchStandIn,
  location: pageLocation,
  console: { log: logged, info: logged, warn: logged, error: logged, debug: logged }
});
/** The page's global object, which is its `window`. */
const page = vm.runInContext("globalThis", context);
page.window = page;
page.self = page;
/** The window's width: the map's box and the panel's 360 pixels at the start. */
page.innerWidth = box.width + 360;

// -------------------------------------------------------------------------------------
// 3. Settling, and the steps.

const SETTLE_LIMIT = 100000;
/** Runs the queued timers and frames, each of which may queue more, until none is left. */
function settle() {
  let ran = 0;
  while (queue.length > 0) {
    if (++ran > SETTLE_LIMIT) { throw new Error("did not settle"); }
    const next = queue.shift();
    if (typeof next.fn !== "function") { continue; }
    if (next.kind === "frame") { next.fn.call(page, performance.now()); }
    else { next.fn.apply(page, next.args); }
  }
}

function byIdOrThrow(id) {
  const e = doc.getElementById(id);
  if (!e) { throw new Error("the page has no element with id " + id); }
  return e;
}
/** The text of each child of the element `id`. */
function texts(id) { return byIdOrThrow(id).children.map(function (c) { return c.textContent; }); }
function text(id) { return byIdOrThrow(id).textContent; }
function hook() {
  const api = page.leylineCity;
  if (!api) { throw new Error("window.leylineCity is not set"); }
  return api;
}
/** A value of the page's realm as plain JSON. */
function plain(value) { return value === undefined ? null : JSON.parse(JSON.stringify(value)); }
function click(id) {
  dispatch(byIdOrThrow(id), makeEvent("click", { button: 0 }));
  settle();
}
function entryButtons() {
  return byIdOrThrow("changes").children.filter(function (b) { return b.tagName === "BUTTON"; });
}
function middle() { return { x: box.width / 2, y: box.height / 2 }; }
function pointer(type, x, y, buttons) {
  return makeEvent(type, {
    button: 0, buttons: buttons, clientX: x, clientY: y, pointerId: 1, pointerType: "mouse"
  });
}
/**
 * The first point, row by row across the map, where a move with no button shows the
 * label; null when none does.
 */
function overAThing() {
  for (let y = 4; y < box.height; y += 8) {
    for (let x = 4; x < box.width; x += 8) {
      dispatch(canvas, pointer("pointermove", x, y, 0));
      if (!byIdOrThrow("hover").hidden) { settle(); return { x: x, y: y }; }
    }
  }
  settle();
  return null;
}
function level() { return hook().drawn().level; }
/** The texts the canvas was given to fill since there were `from` of them. */
function textsSince(from) { return canvas ? canvas.__texts.slice(from) : []; }
/** Whether the element `id` is hidden, and its text. */
function shown(id) { return { hidden: byIdOrThrow(id).hidden, text: text(id) }; }
/** The element under `root` (or `root` itself) whose id is `id`, or null. */
function descendant(root, id) {
  if (root.nodeType === 1 && root.id === id) { return root; }
  for (const child of root.children || []) {
    const found = descendant(child, id);
    if (found) { return found; }
  }
  return null;
}
function codeElement() { return descendant(byIdOrThrow("selection"), "code"); }
/** The text of the child of `row` with the class `name`, or null. */
function part(row, name) {
  const found = row.children.find(function (c) { return c.classList.contains(name); });
  return found ? found.textContent : null;
}
function isFold(e) { return e.tagName === "BUTTON" && e.classList.contains("fold"); }
/** The rows of the code shown: `[no, sign, text]`, a fold `["fold", text]`; null with none. */
function codeRows() {
  const code = codeElement();
  if (!code) { return null; }
  return code.children.map(function (c) {
    return isFold(c) ? ["fold", c.textContent] : [part(c, "no"), part(c, "sign"), part(c, "text")];
  });
}
/** The class of each row of the code shown; null with none. */
function codeClasses() {
  const code = codeElement();
  return code ? code.children.map(function (c) { return c.className; }) : null;
}
/** The text of the label shown for a thing with no code, or null. */
function noCode() {
  const label = descendant(byIdOrThrow("selection"), "no-code");
  return label ? label.textContent : null;
}
/** The text of the element under the selection whose id is `id`, or null. */
function selectionPart(id) {
  const found = descendant(byIdOrThrow("selection"), id);
  return found ? found.textContent : null;
}
/** The buttons of the users' list shown, in order; empty with none. */
function userButtons() {
  const list = descendant(byIdOrThrow("selection"), "users");
  if (!list) { return []; }
  const found = [];
  (function walk(e) {
    e.children.forEach(function (c) {
      if (c.tagName === "BUTTON" && c.classList.contains("user")) { found.push(c); } else { walk(c); }
    });
  })(list);
  return found;
}
/** The users' list shown, by the text of each button; null with none. */
function usersShown() {
  return descendant(byIdOrThrow("selection"), "users") ? userButtons().map(function (b) { return b.textContent; }) : null;
}
/** The id of each child of the selection, in order (`""` for one with none). */
function selectionIds() { return byIdOrThrow("selection").children.map(function (c) { return c.id; }); }
/** What the label at the pointer names at the middle of the view, or null. */
function atMiddle() {
  const m = middle();
  dispatch(canvas, pointer("pointermove", m.x, m.y, 0));
  settle();
  const hover = byIdOrThrow("hover");
  const name = hover.hidden ? null : hover.textContent;
  dispatch(canvas, pointer("pointerleave", m.x, m.y, 0));
  settle();
  return name;
}
/**
 * What has the keyboard's focus: `#id` for an element with an id, else its tag, its
 * classes and its text; null for nothing.
 */
function focusName() {
  if (!focused) { return null; }
  if (focused.id) { return "#" + focused.id; }
  return focused.localName + "." + focused.className + " " + focused.textContent;
}
/** What has the focus, what is selected, what is at the middle and the back button's text. */
function afterChoice() {
  return {
    focus: focusName(),
    selected: plain(hook().selected()),
    middle: atMiddle(),
    back: selectionPart("back"),
    ids: selectionIds()
  };
}
/** A click on the map at the point `(x, y)`. */
function clickAt(x, y) {
  dispatch(canvas, pointer("pointerdown", x, y, 1));
  dispatch(canvas, pointer("pointerup", x, y, 0));
  settle();
}
/**
 * For each name the label at the pointer shows, the first point, row by row across the
 * map, where a move with no button shows it.
 */
function namedPoints() {
  const found = new Map();
  for (let y = 4; y < box.height; y += 8) {
    for (let x = 4; x < box.width; x += 8) {
      dispatch(canvas, pointer("pointermove", x, y, 0));
      const hover = byIdOrThrow("hover");
      if (!hover.hidden && !found.has(hover.textContent)) { found.set(hover.textContent, { x: x, y: y }); }
    }
  }
  dispatch(canvas, pointer("pointerleave", 1, 1, 0));
  settle();
  return found;
}

const report = { ok: false, error: null };
const canvas = byId.get("canvas") || null;
let description = null;

const steps = [
  ["boot", function () {
    scripts.forEach(function (s, i) {
      new vm.Script(s.text, { filename: "page-script-" + (i + 1) + ".js" }).runInContext(context);
    });
    const firstFrameCalls = canvas ? canvas.__calls : 0;
    settle();
    const api = page.leylineCity;
    report.boot = {
      scripts: scripts.length,
      hook: api !== undefined && api !== null,
      version: api ? plain(api.version) : null,
      first_draw_ms: api ? plain(api.firstDrawMs) : null,
      canvas: canvas ? { width: canvas.width, height: canvas.height } : null,
      first_frame_calls: firstFrameCalls,
      title: text("title"),
      document_title: titleElement ? titleElement.textContent : null,
      sentences: texts("sentences"),
      revisions: texts("revisions"),
      legend: texts("legend"),
      notes: texts("notes"),
      notes_title_hidden: byIdOrThrow("notes-title").hidden,
      changes_title: text("changes-title"),
      entries: entryButtons().map(function (b) {
        const address = b.children.find(function (c) { return c.classList.contains("address"); });
        return { entry: b.getAttribute("data-entry"), address: address ? address.textContent : null };
      }),
      selection_hidden: byIdOrThrow("selection").hidden,
      at_fit: api ? plain(api.drawn()) : null
    };
  }],
  ["levels", function () {
    // Down to blocks (at least one click, so that blocks is seen), then up.
    const levels = [];
    report.levels = { levels: levels };
    let n = 0;
    do {
      if (++n > 200) { throw new Error("200 clicks of zoom-out did not reach blocks"); }
      const from = canvas ? canvas.__texts.length : 0;
      click("zoom-out");
      levels.push({ click: "zoom-out", drawn: plain(hook().drawn()), texts: textsSince(from) });
    } while (level() !== "blocks");
    n = 0;
    while (level() !== "definition names") {
      if (++n > 200) { throw new Error("200 clicks of zoom-in did not reach definition names"); }
      const from = canvas ? canvas.__texts.length : 0;
      click("zoom-in");
      levels.push({ click: "zoom-in", drawn: plain(hook().drawn()), texts: textsSince(from) });
    }
    click("fit");
    report.levels.after_fit = plain(hook().drawn());
  }],
  ["select", function () {
    description = JSON.parse(descriptionElement.text);
    const things = (description.blocks || []).concat(description.buildings || []);
    const selects = [];
    report.select = { selects: selects };
    things.filter(function (t) { return t.drawn === "present"; }).forEach(function (t) {
      const found = hook().select(t.address);
      settle();
      selects.push({
        address: t.address,
        found: plain(found),
        selected: plain(hook().selected()),
        lit: plain(hook().lit()),
        selection: texts("selection"),
        code: codeRows(),
        code_classes: codeClasses(),
        no_code: noCode(),
        code_long: codeElement() ? codeElement().classList.contains("long") : null,
        code_digits: codeElement() ? codeElement().style.getPropertyValue("--digits") : null,
        users_title: selectionPart("users-title"),
        users: usersShown(),
        users_elsewhere: selectionPart("users-elsewhere")
      });
    });
  }],
  ["unfold", function () {
    // The first thing whose code has a fold: chosen again, then its first fold clicked,
    // then chosen once more.
    report.unfold = null;
    const first = report.select.selects.find(function (s) {
      return Array.isArray(s.code) && s.code.some(function (row) { return row[0] === "fold"; });
    });
    if (!first) { return; }
    hook().select(first.address);
    settle();
    const before = codeRows();
    const fold = codeElement().children.find(isFold);
    focused = fold;
    dispatch(fold, makeEvent("click", { button: 0 }));
    settle();
    const after = codeRows();
    const focusOnCode = focused !== null && focused === codeElement();
    // Chosen once more: its folds are closed again.
    hook().select(null);
    settle();
    hook().select(first.address);
    settle();
    report.unfold = {
      address: first.address, before: before, after: after, again: codeRows(), focus_on_code: focusOnCode
    };
  }],
  ["outlines", function () {
    // Each outline (a thing not drawn present) found under the pointer at the fitted view
    // is chosen by a click on the map, and its code recorded; then nothing is chosen.
    const outlines = [];
    report.outlines = outlines;
    const things = (description.blocks || []).concat(description.buildings || [])
      .filter(function (t) { return t.drawn !== "present"; });
    if (things.length === 0) { return; }
    click("fit");
    const points = namedPoints();
    things.forEach(function (t) {
      const name = description.blocks.indexOf(t) >= 0 ? t.path : t.address;
      const at = points.get(name);
      const record = { address: t.address, drawn: t.drawn, found: at !== undefined };
      if (at) {
        clickAt(at.x, at.y);
        record.selected = plain(hook().selected());
        record.code = codeRows();
        record.no_code = noCode();
      }
      outlines.push(record);
    });
    hook().select(null);
    settle();
  }],
  ["select_none", function () {
    hook().select(null);
    settle();
    report.select_none = {
      selected: plain(hook().selected()),
      lit: plain(hook().lit()),
      selection_hidden: byIdOrThrow("selection").hidden
    };
    // An address no thing, change or join of the description holds.
    const held = new Set();
    (description.blocks || []).concat(description.buildings || []).forEach(function (t) {
      held.add(t.address);
      if (typeof t.now === "string") { held.add(t.now); }
    });
    (description.changes || []).forEach(function (c) {
      held.add(c.address);
      if (typeof c.from === "string") { held.add(c.from); }
    });
    let madeUp = "no such address";
    while (held.has(madeUp)) { madeUp += "!"; }
    const found = hook().select(madeUp);
    settle();
    report.select_none.made_up = {
      address: madeUp, found: plain(found), selected: plain(hook().selected())
    };
  }],
  ["list", function () {
    const clicks = [];
    report.list = { list_clicks: clicks };
    const list = byIdOrThrow("changes");
    entryButtons().forEach(function (b) {
      dispatch(list, makeEvent("click", { target: b, button: 0 }));
      settle();
      const record = {
        entry: b.getAttribute("data-entry"),
        selected: plain(hook().selected()),
        current: entryButtons()
          .filter(function (e) { return e.getAttribute("aria-current") !== null; })
          .map(function (e) { return e.getAttribute("data-entry"); })
      };
      const m = middle();
      dispatch(canvas, pointer("pointerdown", m.x, m.y, 1));
      dispatch(canvas, pointer("pointerup", m.x, m.y, 0));
      settle();
      record.map_click = plain(hook().selected());
      // A move with no button at the same point, then the pointer leaving the canvas.
      dispatch(canvas, pointer("pointermove", m.x, m.y, 0));
      settle();
      record.hover = shown("hover");
      dispatch(canvas, pointer("pointerleave", m.x, m.y, 0));
      settle();
      record.hover_hidden_after_leave = byIdOrThrow("hover").hidden;
      clicks.push(record);
    });
  }],
  ["users", function () {
    // The first cause with a direct user drawn: chosen, then its first user, then back;
    // then to that user again before a click on an entry of the list, and once more
    // before a click on the map.
    report.users = null;
    const reach = description.reach;
    const cause = reach ? (reach.causes || []).find(function (c) { return c.direct.length > 0; }) : null;
    if (!cause) { return; }
    function toFirstUser() {
      hook().select(cause.cause);
      settle();
      dispatch(userButtons()[0], makeEvent("click", { button: 0 }));
      settle();
    }
    hook().select(cause.cause);
    settle();
    const record = { cause: cause.cause, list: usersShown(), ids: selectionIds() };
    report.users = record;
    if (userButtons().length === 0) { return; }
    // A click gives the button clicked the focus, as a browser does.
    focused = userButtons()[0];
    dispatch(focused, makeEvent("click", { button: 0 }));
    settle();
    record.to_user = afterChoice();
    const back = descendant(byIdOrThrow("selection"), "back");
    if (back) {
      focused = back;
      dispatch(back, makeEvent("click", { button: 0 }));
      settle();
    }
    record.back = afterChoice();
    toFirstUser();
    const entry = entryButtons()[0];
    dispatch(byIdOrThrow("changes"), makeEvent("click", { target: entry, button: 0 }));
    settle();
    record.after_list = { selected: plain(hook().selected()), back: selectionPart("back") };
    toFirstUser();
    const m = middle();
    clickAt(m.x, m.y);
    record.after_map = { selected: plain(hook().selected()), back: selectionPart("back") };
    hook().select(null);
    settle();
  }],
  ["escape", function () {
    // First a selection, so that Escape has something to clear.
    const first = (description.blocks || []).concat(description.buildings || [])
      .find(function (t) { return t.drawn === "present"; });
    if (first) {
      hook().select(first.address);
      settle();
    }
    report.escape = { before: first ? plain(hook().selected()) : null };
    dispatch(doc, makeEvent("keydown", { key: "Escape", code: "Escape" }));
    settle();
    report.escape.selected = plain(hook().selected());
  }],
  ["drag_and_wheel", function () {
    click("fit");
    // A point over a thing, found by moving over the map with no button.
    const over = overAThing();
    const at = over || middle();
    const record = { over: over ? shown("hover") : null };
    report.drag_and_wheel = record;
    // A drag: the view moves with the pointer, so the thing stays under it.
    dispatch(canvas, pointer("pointerdown", at.x, at.y, 1));
    settle();
    dispatch(canvas, pointer("pointermove", at.x + 50, at.y, 1));
    settle();
    record.after_drag = shown("hover");
    dispatch(canvas, pointer("pointerup", at.x + 50, at.y, 0));
    settle();
    // Over the thing again, then a wheel.
    dispatch(canvas, pointer("pointermove", at.x + 50, at.y, 0));
    settle();
    record.before_wheel = shown("hover");
    dispatch(canvas, makeEvent("wheel", {
      clientX: at.x + 50, clientY: at.y, deltaX: 0, deltaY: 120, deltaZ: 0, deltaMode: 0
    }));
    settle();
    record.after_wheel = shown("hover");
    // The fit button, with the pointer resting on the thing.
    click("fit");
    dispatch(canvas, pointer("pointermove", at.x, at.y, 0));
    settle();
    record.before_fit = shown("hover");
    click("fit");
    record.after_fit = shown("hover");
    // Over the thing, then to a corner of the map: the fit leaves a margin of empty
    // ground on every side, so no thing is under the pixel (1, 1).
    dispatch(canvas, pointer("pointermove", at.x, at.y, 0));
    settle();
    record.before_nothing = shown("hover");
    dispatch(canvas, pointer("pointermove", 1, 1, 0));
    settle();
    record.over_nothing = shown("hover");
    // A touch over the thing.
    dispatch(canvas, makeEvent("pointermove", {
      button: -1, buttons: 0, clientX: at.x, clientY: at.y, pointerId: 2, pointerType: "touch"
    }));
    settle();
    record.touch = shown("hover");
    dispatch(canvas, pointer("pointercancel", at.x, at.y, 0));
    settle();
  }],
  ["dark", function () {
    scheme = "dark";
    mediaLists.forEach(function (list) {
      const event = makeEvent("change", { matches: list.matches, media: list.media });
      dispatch(list, event);
      if (typeof list.onchange === "function") { list.onchange.call(list, event); }
    });
    settle();
    report.dark = { undeclared: undeclared.slice() };
  }],
  ["resize", function () {
    box = { width: 900, height: 600 };
    dispatch({ __listeners: windowListeners }, makeEvent("resize", { target: page }));
    observers.forEach(function (o) {
      if (o.__targets.length > 0) {
        const entries = o.__targets.map(function (t) {
          return { target: t, contentRect: t.getBoundingClientRect() };
        });
        o.__callback.call(o, entries, o);
      }
    });
    settle();
    report.resize = { canvas: canvas ? { width: canvas.width, height: canvas.height } : null };
  }],
  ["panel", panelStep]
];

/** The window made `width` pixels wide, and told so. */
function windowWidth(width) {
  page.innerWidth = width;
  dispatch({ __listeners: windowListeners }, makeEvent("resize", { target: page }));
  settle();
}
/** The width of the panel as the hook, the root's style and the handle each say it. */
function panelState() {
  const handle = byIdOrThrow("panel-handle");
  return {
    width: plain(hook().panelWidth()),
    style: doc.documentElement.style.getPropertyValue("--panel-width"),
    now: handle.getAttribute("aria-valuenow"),
    min: handle.getAttribute("aria-valuemin"),
    max: handle.getAttribute("aria-valuemax")
  };
}
/** A key pressed on the handle, then met by the document, as a browser bubbles it. */
function keyOnHandle(key) {
  const event = makeEvent("keydown", { key: key, code: key });
  dispatch(byIdOrThrow("panel-handle"), event);
  dispatch(doc, event);
  settle();
  return { key: key, default_prevented: event.defaultPrevented, state: panelState() };
}
/** What the map shows: what is at the middle of the view, what is drawn, what is chosen. */
function mapView() {
  return { middle: atMiddle(), drawn: plain(hook().drawn()), selected: plain(hook().selected()) };
}
/**
 * The handle on the panel's left edge: dragged wider, narrower and past each bound, a
 * drag cancelled, moved by keys, put back by a double click, and held within a window
 * made narrower; with a thing chosen all along.
 */
function panelStep() {
  const handle = byIdOrThrow("panel-handle");
  const root = doc.documentElement;
  const width = page.innerWidth;
  const first = (description.blocks || []).concat(description.buildings || [])
    .find(function (t) { return t.drawn === "present"; });
  hook().select(first ? first.address : null);
  settle();
  const record = { window: width, chosen: first ? first.address : null, start: panelState(), drags: [] };
  report.panel = record;
  // The label shown over a thing, then a drag begun on the handle.
  const over = overAThing();
  record.hover_before = over ? !byIdOrThrow("hover").hidden : null;
  const down = pointer("pointerdown", width - 360, 300, 1);
  dispatch(handle, down);
  settle();
  record.down = { hover_hidden: byIdOrThrow("hover").hidden, resizing: root.classList.contains("resizing") };
  [width - 500, width - 300, width - 100, 10].forEach(function (x) {
    dispatch(handle, pointer("pointermove", x, 300, 1));
    settle();
    record.drags.push({ x: x, state: panelState() });
  });
  dispatch(handle, pointer("pointerup", 10, 300, 0));
  dispatch(handle, pointer("pointermove", width - 600, 300, 0));
  settle();
  record.after_up = { state: panelState(), resizing: root.classList.contains("resizing") };
  // A drag cancelled: moves after it change nothing.
  dispatch(handle, pointer("pointerdown", 10, 300, 1));
  dispatch(handle, pointer("pointermove", width - 400, 300, 1));
  dispatch(handle, pointer("pointercancel", width - 400, 300, 0));
  dispatch(handle, pointer("pointermove", width - 700, 300, 0));
  settle();
  record.after_cancel = { state: panelState(), resizing: root.classList.contains("resizing") };
  dispatch(handle, makeEvent("dblclick", { button: 0, clientX: width - 400, clientY: 300 }));
  settle();
  record.double_click = panelState();
  // The keys, with the map's view before and after.
  record.view_before = mapView();
  record.keys = ["ArrowLeft", "ArrowRight", "ArrowRight"].map(keyOnHandle);
  record.view_after = mapView();
  dispatch(handle, pointer("pointerdown", width - 360, 300, 1));
  dispatch(handle, pointer("pointermove", width - 100, 300, 1));
  dispatch(handle, pointer("pointerup", width - 100, 300, 0));
  settle();
  record.key_at_least = keyOnHandle("ArrowRight");
  dispatch(handle, makeEvent("dblclick", { button: 0, clientX: width - 280, clientY: 300 }));
  settle();
  // A window made narrower, narrower than both can take, then as wide as at the start.
  record.windows = [560, 400, width].map(function (w) {
    windowWidth(w);
    return { window: w, state: panelState() };
  });
}

// -------------------------------------------------------------------------------------
// 4. The steps that give the page a description, one to a run.

/** The view in force, as the hook gives it. */
function viewNow() { return plain(hook().view()); }
/** Gives the page the `i`th description given to the run. */
function give(i) {
  hook().give(given.give[i]);
  settle();
}
/** What the panel shows that is computed from the description, and what is drawn. */
function panelNow() {
  return {
    title: text("title"),
    document_title: titleElement ? titleElement.textContent : null,
    sentences: texts("sentences"),
    revisions: texts("revisions"),
    legend: texts("legend"),
    notes: texts("notes"),
    notes_title_hidden: byIdOrThrow("notes-title").hidden,
    changes_title: text("changes-title"),
    entries: entryButtons().map(function (b) {
      const address = b.children.find(function (c) { return c.classList.contains("address"); });
      return { entry: b.getAttribute("data-entry"), address: address ? address.textContent : null };
    }),
    current: entryButtons()
      .filter(function (e) { return e.getAttribute("aria-current") !== null; })
      .map(function (e) { return e.getAttribute("data-entry"); }),
    selection_hidden: byIdOrThrow("selection").hidden,
    selection: texts("selection"),
    hover: shown("hover"),
    drawn: plain(hook().drawn()),
    selected: plain(hook().selected()),
    view: viewNow()
  };
}
/** How many listeners each target the page listens on holds, by type. */
function listenerCounts() {
  const counts = {};
  function count(name, target) {
    ["click", "pointerdown", "pointermove", "pointerup", "pointerleave", "pointercancel",
      "lostpointercapture", "wheel", "keydown", "dblclick", "resize", "change"].forEach(function (type) {
      const n = target.__listeners.of(type).length;
      if (n > 0) { counts[name + " " + type] = n; }
    });
  }
  ["canvas", "panel-handle", "changes", "zoom-in", "zoom-out", "fit", "selection", "scroll"]
    .forEach(function (id) { count("#" + id, byIdOrThrow(id)); });
  count("document", doc);
  count("window", { __listeners: windowListeners });
  mediaLists.forEach(function (list, i) { count("media " + i, list); });
  counts.observers = observers.filter(function (o) { return o.__targets.length > 0; }).length;
  return counts;
}

/** Clicks `button` until `done` holds of the level drawn. */
function zoomUntil(button, done) {
  for (let n = 0; !done(level()); n++) {
    if (n >= 200) { throw new Error("200 clicks of " + button + " did not reach the level"); }
    click(button);
  }
}

const GIVE_STEPS = {
  /** After a zoom, a choice, a wider panel and a scroll of the list, a second description. */
  give_keeps_the_place: function () {
    click("zoom-in");
    hook().select(given.args.choose);
    settle();
    keyOnHandle("ArrowLeft");
    keyOnHandle("ArrowLeft");
    byIdOrThrow("scroll").scrollTop = 120;
    const before = {
      view: viewNow(), selected: plain(hook().selected()), panel: plain(hook().panelWidth()),
      scroll: byIdOrThrow("scroll").scrollTop
    };
    give(0);
    report.give_keeps_the_place = {
      before: before,
      after: {
        view: viewNow(), selected: plain(hook().selected()), panel: plain(hook().panelWidth()),
        scroll: byIdOrThrow("scroll").scrollTop
      },
      code: codeRows(),
      code_classes: codeClasses(),
      panel: panelNow()
    };
  },
  /** What arrived, before any give and after one. */
  give_says_what_arrived: function () {
    const first = plain(hook().arrived());
    give(0);
    report.give_says_what_arrived = { before: first, after: plain(hook().arrived()), panel: panelNow() };
  },
  /** A choice whose address the second description does not draw. */
  give_clears_a_choice_that_is_gone: function () {
    hook().select(given.args.choose);
    settle();
    const before = plain(hook().selected());
    give(0);
    const after = panelNow();
    const label = selectionPart("no-longer");
    // Escape clears the label too.
    dispatch(doc, makeEvent("keydown", { key: "Escape", code: "Escape" }));
    settle();
    report.give_clears_a_choice_that_is_gone = {
      before: before, after: after, label: label, after_escape: panelNow()
    };
  },
  /** Every description given in turn, then one wheel step. */
  give_twice_adds_nothing_twice: function () {
    const listeners = listenerCounts();
    given.give.forEach(function (d, i) { give(i); });
    const after = panelNow();
    click("fit");
    const m = middle();
    const k = hook().view().k;
    dispatch(canvas, makeEvent("wheel", {
      clientX: m.x, clientY: m.y, deltaX: 0, deltaY: 120, deltaZ: 0, deltaMode: 0
    }));
    settle();
    report.give_twice_adds_nothing_twice = {
      listeners_before: listeners,
      listeners_after: listenerCounts(),
      after: after,
      wheel: { before: k, after: plain(hook().view().k) }
    };
  },
  /** The description the page holds, given again: unmoved, then after a zoom. */
  give_of_the_same_changes_nothing: function () {
    const fitted = viewNow();
    give(0);
    const fittedAfter = { view: viewNow(), arrived: plain(hook().arrived()) };
    click("zoom-in");
    const zoomed = viewNow();
    give(0);
    report.give_of_the_same_changes_nothing = {
      fitted: fitted, fitted_after: fittedAfter,
      zoomed: zoomed, zoomed_after: { view: viewNow(), arrived: plain(hook().arrived()) }
    };
  },
  /** A page with no description, then one given. */
  a_page_with_no_description_takes_one: function () {
    const before = panelNow();
    const arrivedBefore = plain(hook().arrived());
    give(0);
    report.a_page_with_no_description_takes_one = {
      before: before, arrived_before: arrivedBefore, after: panelNow(), arrived: plain(hook().arrived())
    };
  },
  /** A page never moved, given a description of another size. */
  a_never_moved_page_stays_fitted: function () {
    const before = viewNow();
    give(0);
    report.a_never_moved_page_stays_fitted = {
      box: { width: box.width, height: box.height }, before: before, after: panelNow()
    };
  },
  /** Things that are no description of version 1, each given in turn, after a choice. */
  give_of_no_description_keeps_what_is_drawn: function () {
    click("zoom-in");
    hook().select(given.args.choose);
    settle();
    const before = panelNow();
    const after = given.give.map(function (d, i) { give(i); return panelNow(); });
    report.give_of_no_description_keeps_what_is_drawn = { before: before, after: after };
  },
  /** A page with no description moved by a wheel step, a drag and the zoom button, then given one. */
  an_empty_page_moved_is_fitted_to_its_first: function () {
    const m = middle();
    dispatch(canvas, makeEvent("wheel", {
      clientX: m.x, clientY: m.y, deltaX: 0, deltaY: 120, deltaZ: 0, deltaMode: 0
    }));
    settle();
    const wheeled = viewNow();
    dispatch(canvas, pointer("pointerdown", m.x, m.y, 1));
    dispatch(canvas, pointer("pointermove", m.x + 60, m.y + 30, 1));
    dispatch(canvas, pointer("pointerup", m.x + 60, m.y + 30, 0));
    settle();
    click("zoom-out");
    const moved = viewNow();
    give(0);
    report.an_empty_page_moved_is_fitted_to_its_first = {
      wheeled: wheeled, moved: moved, after: panelNow()
    };
  },
  /** A choice gone, the same description given again, then one that holds it once more. */
  give_brings_back_a_choice: function () {
    hook().select(given.args.choose);
    settle();
    give(0);
    const gone = panelNow();
    give(0);
    const again = panelNow();
    give(1);
    report.give_brings_back_a_choice = {
      gone: gone, again: again, back: panelNow(), code: codeRows(), label: selectionPart("no-longer")
    };
  },
  /** A choice gone, then another thing chosen, then a description that holds the first. */
  another_choice_forgets_the_gone: function () {
    hook().select(given.args.choose);
    settle();
    give(0);
    hook().select(given.args.other);
    settle();
    give(1);
    report.another_choice_forgets_the_gone = { after: panelNow(), label: selectionPart("no-longer") };
  },
  /** A zoom, the fit button, then a description of another size. */
  the_fit_button_keeps_the_page_fitted: function () {
    click("zoom-in");
    const zoomed = viewNow();
    click("fit");
    give(0);
    report.the_fit_button_keeps_the_page_fitted = { zoomed: zoomed, after: panelNow() };
  },
  /** A description given while the map is held but not yet dragged past its threshold. */
  give_while_a_drag_is_held_still: function () {
    const m = middle();
    dispatch(canvas, pointer("pointerdown", m.x, m.y, 1));
    dispatch(canvas, pointer("pointermove", m.x + 1, m.y + 1, 1));
    settle();
    const before = viewNow();
    give(0);
    const afterGive = viewNow();
    dispatch(canvas, pointer("pointermove", m.x + 40, m.y, 1));
    settle();
    const moved = viewNow();
    dispatch(canvas, pointer("pointerup", m.x + 40, m.y, 0));
    settle();
    report.give_while_a_drag_is_held_still = {
      before: before, given: afterGive, moved: moved, selected: plain(hook().selected())
    };
  },
  /** A description given while the handle is held but not yet moved. */
  give_while_the_handle_is_held_still: function () {
    const handle = byIdOrThrow("panel-handle");
    const width = page.innerWidth;
    dispatch(handle, pointer("pointerdown", width - 360, 300, 1));
    settle();
    const before = plain(hook().panelWidth());
    give(0);
    const afterGive = plain(hook().panelWidth());
    dispatch(handle, pointer("pointermove", width - 400, 300, 1));
    settle();
    const moved = plain(hook().panelWidth());
    dispatch(handle, pointer("pointerup", width - 400, 300, 0));
    settle();
    report.give_while_the_handle_is_held_still = { before: before, given: afterGive, moved: moved };
  },
  /** A user chosen from the list of a cause, then a description given. */
  give_keeps_the_way_back: function () {
    hook().select(given.args.cause);
    settle();
    dispatch(userButtons()[0], makeEvent("click", { button: 0 }));
    settle();
    const before = { selected: plain(hook().selected()), back: selectionPart("back") };
    give(0);
    report.give_keeps_the_way_back = {
      before: before,
      after: { selected: plain(hook().selected()), back: selectionPart("back"), ids: selectionIds() }
    };
  },
  /** A second description given while the map is dragged, then while the handle is held. */
  give_while_held: function () {
    const handle = byIdOrThrow("panel-handle");
    const m = middle();
    dispatch(canvas, pointer("pointerdown", m.x, m.y, 1));
    dispatch(canvas, pointer("pointermove", m.x + 40, m.y, 1));
    settle();
    give(0);
    dispatch(canvas, pointer("pointermove", m.x + 80, m.y + 20, 1));
    settle();
    const dragged = viewNow();
    dispatch(canvas, pointer("pointerup", m.x + 80, m.y + 20, 0));
    settle();
    const width = page.innerWidth;
    dispatch(handle, pointer("pointerdown", width - 360, 300, 1));
    dispatch(handle, pointer("pointermove", width - 400, 300, 1));
    settle();
    give(1);
    dispatch(handle, pointer("pointermove", width - 440, 300, 1));
    dispatch(handle, pointer("pointerup", width - 440, 300, 0));
    settle();
    report.give_while_held = {
      dragged: dragged, after_drag: viewNow(), panel: plain(hook().panelWidth()), after: panelNow()
    };
  },
  /**
   * What is drawn after each of `args.actions`: `["far"]` zooms out to the level blocks,
   * `["near"]` in from it to the next level, `["select", address]` chooses,
   * `["kind", value]` sets the control and `["give", i]` gives the `i`th description.
   */
  lines_shown: function () {
    report.lines_shown = given.args.actions.map(function (action) {
      let answer = null;
      if (action[0] === "far") { zoomUntil("zoom-out", function (l) { return l === "blocks"; }); }
      else if (action[0] === "near") { zoomUntil("zoom-in", function (l) { return l !== "blocks"; }); }
      else if (action[0] === "select") { answer = hook().select(action[1]); settle(); }
      else if (action[0] === "kind") { answer = hook().kind(action[1]); settle(); }
      else if (action[0] === "give") { give(action[1]); }
      else { throw new Error("no action " + action[0]); }
      return {
        action: action,
        answer: plain(answer),
        level: level(),
        lines: plain(hook().lines()),
        selection: texts("selection"),
        kind_hidden: byIdOrThrow("kind").hidden
      };
    });
  }
};

// -------------------------------------------------------------------------------------
// 5. The steps of the live page: the step sends the stream its messages and answers the
//    page's fetches, then lets the page's promises run (`flush`).

/** The first child of the panel's header, and its children, as the step sees them. */
function liveNow() {
  const kids = byIdOrThrow("head").children;
  const first = kids.length ? kids[0] : null;
  if (!first) { return null; }
  return {
    tag: first.localName,
    id: first.id,
    role: first.getAttribute("role"),
    class: first.className,
    style: Object.keys(first.style).length,
    head: kids.map(function (k) { return k.id; }),
    children: first.children.map(function (c) {
      return {
        tag: c.localName, text: c.textContent, elements: c.children.length,
        class: c.className, style: Object.keys(c.style).length, writes: c.__writes
      };
    })
  };
}
/** What the live element's lines say: the state's, then the reach's. */
function labels() {
  const live = liveNow();
  if (!live) { throw new Error("the panel's header has no child"); }
  return live.children.map(function (c) { return c.text; });
}
function theStream() {
  if (streams.length !== 1) { throw new Error("the page opened " + streams.length + " streams"); }
  return streams[0];
}
/** A message of the stream: the state's keys, in their order. */
function message(state, number, reach, reason, error) {
  return JSON.stringify({
    state: state, number: number, made: number === null ? null : 1,
    reach: reach === undefined ? null : reach,
    reason: reason === undefined ? null : reason,
    error: error === undefined ? null : error
  });
}
function send(data) {
  theStream().__deliver(makeEvent("message", { data: data }));
  settle();
}
function streamFails() {
  theStream().readyState = 0;
  theStream().__deliver(makeEvent("error", {}));
  settle();
}
function fetchesNow() {
  return fetches.map(function (f) { return { url: f.url, options: f.options !== null, answered: f.answered }; });
}
/** Lets the page's promises run, and its timers and frames after them. */
async function flush() {
  for (let i = 0; i < 4; i++) {
    await new Promise(function (resolve) { setImmediate(resolve); });
    settle();
  }
}
function unanswered(i) {
  const f = fetches[i];
  if (!f) { throw new Error("there is no fetch " + i + " (" + fetches.length + " made)"); }
  if (f.answered) { throw new Error("fetch " + i + " is answered already"); }
  f.answered = true;
  return f;
}
/** Answers the `i`th fetch with `status`, `headers` and `body`. */
async function answerFetch(i, status, headers, body) {
  unanswered(i).resolve(responseOf(status, headers, body));
  await flush();
}
/** The `i`th fetch fails. */
async function rejectFetch(i) {
  unanswered(i).reject(new TypeError("Failed to fetch"));
  await flush();
}
/** The `k`th description given to the run, as the server's body. */
function body(k) { return JSON.stringify(given.give[k]); }
const ANSWER = "Leyline-Answer";
function header(n) { const h = {}; h[ANSWER] = n; return h; }
/** What the live page holds and has asked, and what it shows. */
function liveState() {
  return {
    labels: labels(), fetches: fetches.length, panel: panelNow(),
    streams: streams.map(function (s) { return { url: s.url, closed: s.__closed }; })
  };
}

const LIVE_STEPS = {
  /** What is said while the answer a message names is not held, and after it is. */
  live_is_not_current_until_drawn: async function () {
    const seen = {};
    // Nothing held, and the first fetch fails: the first answer is still being worked out.
    send(message("following", 1));
    seen.first_asked = labels();
    await rejectFetch(0);
    seen.first_failed = labels();
    await flush();
    seen.first_failed_later = labels();
    send(message("following", 1));
    await answerFetch(1, 200, header("1"), body(0));
    seen.first_drawn = labels();
    send(message("following", 1, "working"));
    seen.held_reach_working = labels();
    // Answer 2, with its reach shown: the reach's line stays until 2 is drawn.
    send(message("following", 2, "in"));
    seen.second_asked = labels();
    await answerFetch(2, 200, header("2"), body(1));
    seen.second_drawn = labels();
    // Answer 3's fetch fails: the page goes on saying it is not current.
    send(message("following", 3));
    seen.third_asked = labels();
    await rejectFetch(3);
    seen.third_failed = labels();
    await flush();
    seen.third_failed_later = labels();
    send(message("following", 4));
    seen.fourth_asked = labels();
    await answerFetch(4, 200, header("4"), body(0));
    seen.fourth_drawn = liveState();
    report.live_is_not_current_until_drawn = seen;
  },
  /** Answer 2 asked, the server answers with its answer 3; then a message naming 3. */
  live_holds_the_header_s_number: async function () {
    send(message("following", 2));
    await answerFetch(0, 200, header("3"), body(0));
    send(message("following", 3));
    await flush();
    report.live_holds_the_header_s_number = liveState();
  },
  /** Answer 1 drawn, then each message of `args.messages` twice: the writes of each line. */
  live_writes_only_what_changes: async function () {
    send(message("following", 1));
    await answerFetch(0, 200, header("1"), body(0));
    const writes = function () { return liveNow().children.map(function (c) { return c.writes; }); };
    const after = [];
    given.args.messages.forEach(function (m) {
      const before = writes();
      send(m);
      send(m);
      const now = writes();
      after.push({ labels: labels(), writes: [now[0] - before[0], now[1] - before[1]] });
    });
    report.live_writes_only_what_changes = after;
  },
  /** Before any message, then after a message of the first answer being worked out. */
  live_first: async function () {
    const before = liveNow();
    send(message("first", null));
    await flush();
    report.live_first = { before: before, after: liveNow(), state: liveState(), urls: fetchesNow() };
  },
  /** A message naming answer 1: one fetch, answered with the first description given. */
  live_takes_an_answer: async function () {
    send(message("following", 1));
    const asked = fetchesNow();
    const waiting = labels();
    await answerFetch(0, 200, header("1"), body(0));
    const after = liveState();
    after.live = liveNow();
    send(message("following", 1));
    await flush();
    report.live_takes_an_answer = {
      asked: asked, waiting: waiting, after: after, again: liveState(), urls: fetchesNow()
    };
  },
  /** Messages naming 3 while 2 is fetched: 3 is fetched after 2, once. */
  live_fetches_once_at_a_time: async function () {
    send(message("following", 2));
    send(message("working", 2));
    send(message("following", 3));
    send(message("working", 3));
    send(message("following", 3));
    const during = liveState();
    await answerFetch(0, 200, header("2"), body(0));
    const between = liveState();
    send(message("following", 3));
    const stillOne = fetches.length;
    await answerFetch(1, 200, header("3"), body(1));
    send(message("following", 3));
    await flush();
    report.live_fetches_once_at_a_time = {
      during: during, between: between, still_one: stillOne, after: liveState(), urls: fetchesNow()
    };
  },
  /** Fetches that fail, each in its way; then one with no number in its header. */
  live_a_failed_fetch_keeps_the_page: async function () {
    const seen = {};
    send(message("following", 1));
    await answerFetch(0, 200, header("1"), body(0));
    seen.first = liveState();
    send(message("following", 2));
    await rejectFetch(1);
    seen.rejected = liveState();
    send(message("following", 2));
    await answerFetch(2, 404, {}, "");
    seen.missing = liveState();
    send(message("following", 2));
    await answerFetch(3, 200, header("2"), "{\"version\": 1, ");
    seen.unparsed = liveState();
    send(message("following", 2));
    await answerFetch(4, 200, header("2"), "{\"version\": 2}");
    seen.no_description = liveState();
    send(message("following", 2));
    await answerFetch(5, 200, {}, body(1));
    seen.no_header = liveState();
    send(message("following", 2));
    await flush();
    seen.held = liveState();
    // A fetch that fails while a later number waits: the later one is fetched after it.
    send(message("following", 3));
    send(message("following", 4));
    await rejectFetch(6);
    seen.failed_while_waiting = liveState();
    await answerFetch(7, 200, header("four"), body(0));
    send(message("following", 4));
    await flush();
    seen.not_a_number = liveState();
    seen.urls = fetchesNow();
    report.live_a_failed_fetch_keeps_the_page = seen;
  },
  /** Answer 1 drawn, then each message of `args.messages` in turn: what is said after each. */
  live_says_working_failed_and_reach: async function () {
    send(message("following", 1));
    await answerFetch(0, 200, header("1"), body(0));
    const after = [];
    given.args.messages.forEach(function (m) {
      send(m);
      after.push(liveNow());
    });
    await flush();
    report.live_says_working_failed_and_reach = { after: after, state: liveState() };
  },
  /** The stream fails while a fetch is under way, then comes back. */
  live_says_stopped: async function () {
    const seen = {};
    send(message("following", 1, "in"));
    seen.following = labels();
    streamFails();
    seen.stopped = labels();
    await answerFetch(0, 200, header("1"), body(0));
    seen.answered = liveState();
    streamFails();
    seen.again = labels();
    send(message("following", 1));
    seen.back = liveState();
    send(message("working", 1, "working"));
    await flush();
    seen.working = liveState();
    // The stream fails again, and comes back naming an answer the page does not hold.
    streamFails();
    send(message("following", 2, "in"));
    seen.unheld = liveState();
    await answerFetch(1, 200, header("2"), body(0));
    seen.drawn = liveState();
    report.live_says_stopped = seen;
  },
  /** The first description given arrives through the fetch; then `args.choose` is chosen. */
  live_code_is_text: async function () {
    send(message("following", 1));
    await answerFetch(0, 200, header("1"), body(0));
    hook().select(given.args.choose);
    settle();
    report.live_code_is_text = { state: liveState(), selected: plain(hook().selected()), code: codeRows() };
  }
};
Object.keys(LIVE_STEPS).forEach(function (name) { GIVE_STEPS[name] = LIVE_STEPS[name]; });

if (giveStep !== null) {
  if (!has(GIVE_STEPS, giveStep)) { cannotReport("no step " + giveStep); }
  steps.splice(1, steps.length - 1, [giveStep, GIVE_STEPS[giveStep]]);
}

// A promise of the page rejected with no one to catch it is a throw of the page.
const unhandled = [];
process.on("unhandledRejection", function (reason) {
  unhandled.push(reason && reason.stack ? String(reason.stack) : String(reason));
});

(async function () {
  let failed = false;
  for (const [name, run] of steps) {
    try {
      await run();
      await new Promise(function (resolve) { setImmediate(resolve); });
      if (unhandled.length > 0) { throw new Error("a promise was rejected unhandled: " + unhandled.join("; ")); }
    } catch (e) {
      const thrown = e !== null && typeof e === "object";
      report.error = {
        step: name,
        message: thrown && "message" in e ? String(e.message) : String(e),
        stack: thrown && e.stack ? String(e.stack) : null
      };
      failed = true;
      break;
    }
  }
  report.ok = !failed;
  report.undeclared = undeclared;
  report.console = consoleLines;
  process.stdout.write(JSON.stringify(report) + "\n");
})();
