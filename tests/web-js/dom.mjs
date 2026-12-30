// The part of the DOM the pages use, by hand: a tree of nodes, attributes, events and the few selectors of
// src/web/assets/*.js. Anything else throws, so a page that starts to use more says so here.

const VOID = new Set(["meta", "link", "input", "img", "br"]);
/// The height of a child of a scrolled element, and of the element itself, in made-up pixels.
export const LINE = 20;
const VIEW = 400;

export class Node {
  parentNode = null;
  childNodes = [];

  get isConnected() {
    return this.parentNode ? this.parentNode.isConnected : this.isRoot === true;
  }

  get textContent() {
    return this.childNodes.map((n) => n.textContent).join("");
  }

  set textContent(text) {
    this.replaceChildren(String(text));
  }

  contains(n) {
    for (let p = n; p; p = p.parentNode) if (p === this) return true;
    return false;
  }

  /// Puts nodes (strings become text) at a place, out of where they were before.
  #insert(place, nodes) {
    for (const n of nodes) {
      const node = n instanceof Node ? n : new Text(String(n));
      const next = place();
      if (next === node) continue;
      node.remove();
      this.childNodes.splice(next ? this.childNodes.indexOf(next) : this.childNodes.length, 0, node);
      node.parentNode = this;
    }
  }

  append(...nodes) {
    this.#insert(() => null, nodes);
  }

  prepend(...nodes) {
    const first = this.childNodes[0];
    this.#insert(() => first, nodes);
  }

  after(...nodes) {
    const all = this.parentNode.childNodes;
    const next = all[all.indexOf(this) + 1];
    if (next) next.before(...nodes);
    else this.parentNode.append(...nodes);
  }

  before(...nodes) {
    this.parentNode.#insert(() => this, nodes);
  }

  remove() {
    if (!this.parentNode) return;
    const all = this.parentNode.childNodes;
    all.splice(all.indexOf(this), 1);
    this.parentNode = null;
  }

  replaceWith(...nodes) {
    if (!this.parentNode) return;
    this.before(...nodes);
    this.remove();
  }

  replaceChildren(...nodes) {
    for (const n of [...this.childNodes]) n.remove();
    this.append(...nodes);
  }
}

class Text extends Node {
  constructor(text) {
    super();
    this.text = text;
  }

  get textContent() {
    return this.text;
  }
}

/// `data-i18n-label` of the attribute <-> `i18nLabel` of the dataset.
const dataAttribute = (k) => "data-" + k.replace(/[A-Z]/g, (c) => "-" + c.toLowerCase());

export class Element extends Node {
  #listeners = new Map();
  #top = 0;

  constructor(tag) {
    super();
    this.tagName = tag.toUpperCase();
    this.attributes = new Map();
    this.value = "";
    this.checked = false;
    this.style = {};
    this.dataset = new Proxy({}, {
      get: (_, k) => this.getAttribute(dataAttribute(k)) ?? undefined,
      set: (_, k, v) => {
        this.setAttribute(dataAttribute(k), v);
        return true;
      },
    });
    const names = () => this.className.split(/\s+/).filter(Boolean);
    const put = (list) => {
      this.className = list.join(" ");
    };
    this.classList = {
      contains: (c) => names().includes(c),
      add: (c) => put([...new Set([...names(), c])]),
      remove: (c) => put(names().filter((n) => n !== c)),
      toggle: (c, on = !names().includes(c)) => (on ? this.classList.add(c) : this.classList.remove(c)),
    };
  }

  setAttribute(k, v) {
    this.attributes.set(k, String(v));
    if (k === "value") this.value = String(v);
  }

  getAttribute(k) {
    return this.attributes.get(k) ?? null;
  }

  toggleAttribute(k) {
    if (!this.attributes.delete(k)) this.attributes.set(k, "");
  }

  get name() {
    return this.getAttribute("name") ?? "";
  }

  get type() {
    return this.getAttribute("type") ?? "";
  }

  get className() {
    return this.getAttribute("class") ?? "";
  }

  set className(v) {
    this.setAttribute("class", v);
  }

  get hidden() {
    return this.attributes.has("hidden");
  }

  set hidden(on) {
    if (on) this.attributes.set("hidden", "");
    else this.attributes.delete("hidden");
  }

  /// Of a dialog.
  showModal() {
    this.open = true;
  }

  close() {
    this.open = false;
  }

  setCustomValidity() {}

  scrollIntoView() {}

  get clientHeight() {
    return VIEW;
  }

  get scrollHeight() {
    return Math.max(VIEW, this.childNodes.reduce((sum, n) => sum + (n.tall ?? LINE), 0));
  }

  /// Of a child of a scrolled element (`tall`, its height when the test sets one); of the scrolled one itself, 0.
  getBoundingClientRect() {
    const all = this.parentNode?.childNodes || [];
    if (!this.parentNode || this.classList.contains("feed")) return { top: 0, bottom: VIEW };
    const top = all.slice(0, all.indexOf(this)).reduce((sum, n) => sum + (n.tall ?? LINE), 0) - this.parentNode.scrollTop;
    return { top, bottom: top + (this.tall ?? LINE) };
  }

  get nextElementSibling() {
    const all = this.parentNode?.childNodes || [];
    return all.slice(all.indexOf(this) + 1).find((n) => n instanceof Element) ?? null;
  }

  focus() {
    let root = this;
    while (root.parentNode) root = root.parentNode;
    root.focused = this;
  }

  get scrollTop() {
    return this.#top;
  }

  set scrollTop(top) {
    this.#top = Math.min(Math.max(0, top), this.scrollHeight - VIEW);
  }

  addEventListener(type, f) {
    this.#listeners.set(type, [...(this.#listeners.get(type) || []), f]);
  }

  /// The fields of a form.
  get elements() {
    return [...this.below()].filter((e) => ["INPUT", "SELECT", "BUTTON"].includes(e.tagName));
  }

  /// The fields of the tests hold nothing the browser would refuse.
  checkValidity() {
    return true;
  }

  /// Runs the listeners of an event on this element and the ones above it.
  fire(type) {
    const e = { type, target: this, preventDefault() {} };
    for (let n = this; n; n = n.parentNode) for (const f of n.#listeners.get(type) || []) f(e);
  }

  /// The elements under this one in the order of the document.
  * below() {
    for (const n of this.childNodes) {
      if (!(n instanceof Element)) continue;
      yield n;
      yield* n.below();
    }
  }

  querySelectorAll(selector) {
    const [, scope, simple] = /^(:scope > )?(\S+)$/.exec(selector) || [];
    const parts = /^([a-z][a-z0-9]*)?(?:\.([\w-]+))?(?:\[([\w-]+)(?:="([^"]*)")?\])?$/.exec(simple || "");
    if (!parts) throw new Error("dom.mjs does not know the selector " + selector);
    const [, tag, name, attribute, value] = parts;
    return [...this.below()].filter((e) => (!scope || e.parentNode === this)
      && (!tag || e.tagName === tag.toUpperCase())
      && (!name || e.classList.contains(name))
      && (!attribute || (value === undefined ? e.attributes.has(attribute) : e.getAttribute(attribute) === value)));
  }

  querySelector(selector) {
    return this.querySelectorAll(selector)[0] ?? null;
  }
}

/// The document of an HTML text written like index.html: closed tags, attributes in double quotes.
export function documentOf(html) {
  const doc = new Element("#document");
  doc.isRoot = true;
  let at = doc;
  for (const [, close, tag, attributes, text] of html.matchAll(/<(\/?)([a-z][a-z0-9]*)([^>]*)>|([^<]+)/g)) {
    if (text !== undefined) {
      if (text.trim()) at.append(text);
    } else if (close) at = at.parentNode;
    else {
      const e = new Element(tag);
      for (const [, k, v] of attributes.matchAll(/([\w-]+)(?:="([^"]*)")?/g)) e.setAttribute(k, v ?? "");
      at.append(e);
      if (!VOID.has(tag)) at = e;
    }
  }
  if (at !== doc) throw new Error("dom.mjs: a tag is not closed: " + at.tagName);
  Object.defineProperty(doc, "activeElement", { get: () => (doc.focused?.isConnected ? doc.focused : doc.body) });
  return Object.assign(doc, {
    cookie: "",
    documentElement: doc.querySelector("html"),
    body: doc.querySelector("body"),
    createElement: (t) => new Element(t),
    createTextNode: (t) => new Text(t),
    getElementById: (id) => [...doc.below()].find((e) => e.getAttribute("id") === id) ?? null,
  });
}
