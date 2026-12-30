// A tab of the web interface in node: the modules of src/web/assets as they are, with a document made of
// index.html and a server that answers from a list of messages. Every tab gets modules of its own (a copy of
// the files in a temporary directory: the `/assets/` of their imports becomes the directory, and the names of
// the browser are the ones of the tab), so two tabs in one test share nothing but their `Browser`.
import { after } from "node:test";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { Node, documentOf } from "./dom.mjs";

const ASSETS = fileURLToPath(new URL("../../src/web/assets/", import.meta.url));
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "viberdb-web-js-"));
after(() => fs.rmSync(tmp, { recursive: true, force: true }));
fs.writeFileSync(path.join(tmp, "package.json"), '{"type": "module"}');

export const html = fs.readFileSync(path.join(ASSETS, "index.html"), "utf8");

/// Lets everything that waits for nothing outside run.
export async function settle() {
  for (let i = 0; i < 20; i++) await new Promise((ok) => setImmediate(ok));
}

/// What the tabs of a browser share: the locks and the channels.
export class Browser {
  held = new Map();
  channels = [];

  /// `navigator.locks` of a tab: the next one in the queue gets the lock when the holder ends or closes.
  locksOf(tab) {
    return {
      request: (name, work) => new Promise((ok, no) => {
        const queue = this.held.get(name) || [];
        this.held.set(name, queue);
        queue.push({ tab, run: () => Promise.resolve().then(work).then(ok, no) });
        if (queue.length === 1) queue[0].run();
      }),
    };
  }

  /// Closes a tab: it hears and answers nothing more, its locks go to the next tabs.
  close(tab) {
    tab.closed = true;
    this.channels = this.channels.filter((c) => c.tab !== tab);
    for (const queue of this.held.values()) {
      const holder = queue[0];
      queue.splice(0, queue.length, ...queue.filter((w) => w.tab !== tab));
      if (holder?.tab === tab) queue[0]?.run();
    }
  }

  channelOf(tab) {
    const browser = this;
    return class {
      constructor(name) {
        Object.assign(this, { name, tab });
        browser.channels.push(this);
      }

      postMessage(data) {
        const copy = structuredClone(data);
        for (const c of browser.channels) {
          if (c !== this && c.name === this.name) queueMicrotask(() => c.onmessage?.({ data: copy }));
        }
      }
    };
  }
}

/// The server of the tests: `messages` as `viberdb messages` gives them (order by time, then by place in the
/// history; `until` exclusive; `last`, then a page of at most `page`), reactions among them.
export class Server {
  source = "live";
  chats = [{ id: 10, name: "Family", kind: "group", members: 3, messages: 1, last: "2026-01-01 10:00:00" }];
  history = [];
  /// {tool, args} of every call, and the calls of a tool answered by the test ({args, answer, fail})
  asked = [];
  held = { events: [], state: [] };

  calls(tool) {
    return this.asked.filter((c) => c.tool === tool).map((c) => c.args);
  }

  messages({ chat, since, until, last, page = 100, offset = 0, reactions }) {
    const ms = (t) => {
      if (!/^@\d+$/.test(t)) throw new Error("the test server knows only exact times: " + t);
      return Number(t.slice(1));
    };
    let rows = this.history.map((m, i) => ({ m, i })).sort((a, b) => a.m.ts - b.m.ts || a.i - b.i).map((r) => r.m)
      .filter((m) => String(m.chat_id) === String(chat) && (reactions || m.type !== "reaction")
        && (since === undefined || m.ts >= ms(since)) && (until === undefined || m.ts < ms(until)));
    if (last) rows = rows.slice(-last);
    const records = rows.slice(offset, offset + page);
    return { records, next: rows.length > offset + page ? { offset: offset + page } : null };
  }

  /// An answer the test gives later.
  #later(kind, args) {
    return new Promise((answer, fail) => this.held[kind].push({ args, answer, fail }));
  }

  async answer(url, body) {
    const at = new URL(url, "http://viberdb");
    if (at.pathname === "/api/about") return { version: "0", site: "https://site/", source: this.source };
    if (at.pathname === "/api/state") {
      const since = at.searchParams.get("since");
      return since === null ? { info: null, copy: null, changed: 0 } : this.#later("state", Number(since));
    }
    const tool = at.pathname.replace("/api/call/", "");
    const args = JSON.parse(body);
    this.asked.push({ tool, args });
    if (tool === "messages") {
      if (this.gate) await this.gate(args);
      return this.messages(args);
    }
    if (tool === "chats") return { records: this.chats.map((c) => ({ ...c })), next: null };
    if (tool === "events") return args.after === undefined ? { records: [], cursor: "0.0.0" } : this.#later("events", args);
    throw new Error("the test server has no " + url);
  }
}

/// The names a module takes from the browser; the others are those of node.
const NAMES = ["document", "window", "location", "navigator", "fetch", "Node", "CSS", "BroadcastChannel", "setTimeout", "setInterval", "ResizeObserver"];
const tabs = (globalThis.viberdbTabs = []);

/// Opens a tab: {document, server, module(name), feed(), timers}. `also` names what a test needs of a module that
/// does not export it ({"i18n.js": "TEXTS"}).
export async function openTab({ server = new Server(), browser = new Browser(), language = "en", also = {} } = {}) {
  const n = tabs.length;
  const document = documentOf(html);
  const tab = { server, browser, document, timers: [], on: {}, entries: [""], opened: [], closed: false };
  // what the page watches the size of: `resized` of the tab tells it, as the browser does before it paints
  const watches = new Set();
  tab.resized = () => { for (const w of watches) w(); };
  const location = { hash: "", href: "http://viberdb/", reload() {} };
  tab.names = {
    document,
    Node,
    CSS: { escape: (s) => s.replace(/[^\w-]/g, "\\$&") },
    location,
    window: { location, addEventListener: (type, f) => { tab.on[type] = f; }, history: { pushState: (_s, _t, hash) => { tab.entries.push(location.hash = hash); }, replaceState: (_s, _t, hash) => { tab.entries[tab.entries.length - 1] = location.hash = hash; } }, open: (url) => { tab.opened.push(url); } },
    navigator: { language, languages: [language], locks: browser.locksOf(tab) },
    BroadcastChannel: browser.channelOf(tab),
    fetch: async (url, { body, method } = {}) => {
      if (method === "HEAD") return { status: server.missing?.(url) ? 404 : 200 };
      try {
        const d = structuredClone(await server.answer(url, body));
        return { ok: true, status: 200, json: async () => d };
      } finally {
        // a closed tab runs nothing more
        if (tab.closed) await new Promise(() => {});
      }
    },
    // the timers run when the test says so
    setTimeout: (f, ms) => tab.timers.push({ f, ms }),
    setInterval: () => 0,
    ResizeObserver: class {
      constructor(f) {
        this.f = f;
        watches.add(f);
      }

      observe() {}

      unobserve() {}

      disconnect() {
        watches.delete(this.f);
      }
    },
  };
  tabs.push(tab);
  const dir = path.join(tmp, "tab" + n);
  fs.mkdirSync(dir);
  // on the first line of the module, so the lines of an error are those of the file
  const prelude = `const { ${NAMES.join(", ")} } = globalThis.viberdbTabs[${n}].names; `;
  for (const name of fs.readdirSync(ASSETS).filter((f) => f.endsWith(".js"))) {
    const source = fs.readFileSync(path.join(ASSETS, name), "utf8").replace(/(from ")\/assets\//g, "$1./");
    fs.writeFileSync(path.join(dir, name), prelude + source + (also[name] ? `\nexport { ${also[name]} };\n` : ""));
  }
  tab.module = (name) => import(pathToFileURL(path.join(dir, name)).href);
  tab.feed = () => document.querySelector(".feed");
  await tab.module("app.js");
  await settle();
  return tab;
}
