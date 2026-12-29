// The pictures of the web interface in the README and on the site, in both languages (spec 022 FR-031): writes the
// made-up profile of examples/demo-screenshot.rs, makes a backup copy of it, serves the copy with `viberdb web`
// and takes the pictures in a clean headless Chrome. Nothing of the user is read: the profile, the copy, the cache
// and the browser live in a temporary directory.
//
//   cargo build --example demo-screenshot --bin viberdb && node examples/screenshots.mjs [OUT]
//
// OUT gets en/web*.png and ru/web*.png; without it docs/en/assets and docs/ru/assets do. CARGO_TARGET_DIR and
// CHROME (default google-chrome-stable) are honoured.
import { execFileSync, spawn } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = dirname(dirname(fileURLToPath(import.meta.url)));
const bin = join(process.env.CARGO_TARGET_DIR || join(root, "target"), "debug");
const [WIDTH, HEIGHT] = [1200, 720];

/// Clicks in the page, by the ids and classes of src/web/assets.
const click = (selector) => `document.querySelector(${JSON.stringify(selector)}).click()`;
/// The pictures: the file, the address of the page, what to do in it, what must be there before the picture.
const SHOTS = [
  { file: "web.png", hash: "#chat=10", ready: ".msg .deleted" },
  { file: "web-card.png", hash: "#chat=20", act: click(".chat-title"), ready: "#people .kept-one img" },
  { file: "web-contacts.png", hash: "#contacts", ready: ".results .person" },
  { file: "web-several.png", hash: "", act: click("#chat-pick") + "; [...document.querySelectorAll('#chat-list input[type=checkbox]')].slice(0, 3).forEach((c) => c.click());"
    + click("#pick-next"), ready: ".export" },
];

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

/// Asks `f` until it gives something true.
async function until(what, f) {
  for (let i = 0; i < 100; i++) {
    const r = await f();
    if (r) return r;
    await sleep(100);
  }
  throw new Error("no " + what + " in 10 seconds");
}

/// A page of a new headless Chrome: `run` evaluates JS in it, `send` is a command of the DevTools protocol.
async function browser(dir, lang) {
  const chrome = spawn(process.env.CHROME || "google-chrome-stable", ["--headless=new", "--no-first-run", "--hide-scrollbars",
    "--user-data-dir=" + dir, "--remote-debugging-port=0", "--accept-lang=" + lang, "about:blank"], { stdio: ["ignore", "ignore", "pipe"] });
  let log = "";
  chrome.stderr.on("data", (d) => { log += d; });
  const port = await until("Chrome", () => /ws:\/\/127\.0\.0\.1:(\d+)/.exec(log)?.[1]);
  const pages = await (await fetch(`http://127.0.0.1:${port}/json`)).json();
  const ws = new WebSocket(pages.find((p) => p.type === "page").webSocketDebuggerUrl);
  await new Promise((r) => ws.addEventListener("open", r));
  const waiting = new Map();
  ws.addEventListener("message", (e) => {
    const m = JSON.parse(e.data);
    waiting.get(m.id)?.(m);
    waiting.delete(m.id);
  });
  let id = 0;
  const send = (method, params = {}) => new Promise((r) => {
    waiting.set(++id, r);
    ws.send(JSON.stringify({ id, method, params }));
  });
  const run = async (expression) => {
    const { result } = await send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
    if (result.exceptionDetails) throw new Error(result.exceptionDetails.exception?.description || "an error in the page");
    return result.result.value;
  };
  await send("Emulation.setDeviceMetricsOverride", { width: WIDTH, height: HEIGHT, deviceScaleFactor: 1, mobile: false });
  const closed = new Promise((r) => chrome.on("exit", r));
  // asked to close, Chrome ends its other processes too, which write into `dir`; killed, it leaves them for a while
  const close = async () => {
    send("Browser.close");
    const timer = setTimeout(() => chrome.kill("SIGKILL"), 5000);
    await closed;
    clearTimeout(timer);
  };
  return { send, run, close };
}

/// The link of a `viberdb web` started on the copy `copy`.
async function serve(copy, env) {
  const child = spawn(join(bin, "viberdb"), ["--backup", copy, "web", "--no-open"], { env, stdio: ["ignore", "ignore", "pipe"] });
  let log = "";
  child.stderr.on("data", (d) => { log += d; });
  const link = await until("link of viberdb web", () => /http:\/\/\S+/.exec(log)?.[0]);
  return { link, close: () => child.kill() };
}

/// Every picture of `lang` into `out`.
async function pictures(lang, out) {
  const dir = mkdtempSync(join(tmpdir(), "viberdb-shots-"));
  // one time zone, so the times in the pictures do not depend on the computer
  const env = { PATH: process.env.PATH, HOME: dir, TZ: "Europe/Minsk", VIBERDB_NO_UPDATE_CHECK: "1" };
  const [profile, copy] = [join(dir, "ViberPC"), join(dir, "copy")];
  let web, chrome;
  try {
    mkdirSync(copy);
    for (const when of ["", "later"]) {
      execFileSync(join(bin, "examples", "demo-screenshot"), [profile, lang, when], { env });
      execFileSync(join(bin, "viberdb"), ["--profile", profile, "backup", copy], { env });
    }
    web = await serve(copy, env);
    chrome = await browser(join(dir, "chrome"), lang);
    const { origin } = new URL(web.link);
    await chrome.send("Page.navigate", { url: web.link });
    await until("list of chats", () => chrome.run("Boolean(document.querySelector('#chat-list button'))"));
    mkdirSync(out, { recursive: true });
    for (const { file, hash, act, ready } of SHOTS) {
      // by way of an empty page: another address of the same page would not load it anew
      await chrome.send("Page.navigate", { url: "about:blank" });
      await chrome.send("Page.navigate", { url: origin + "/" + hash });
      await until("chats and messages", () => chrome.run(`Boolean(document.querySelector('#chat-list button') && ${hash.startsWith("#chat") ? "document.querySelector('.msg')" : "true"})`));
      if (act) await chrome.run(act);
      await until(file + ": " + ready, () => chrome.run(`Boolean(document.querySelector(${JSON.stringify(ready)}))`));
      await until("pictures of " + file, () => chrome.run("[...document.images].every((i) => i.complete)"));
      await chrome.run("{ const f = document.querySelector('.feed'); if (f) f.scrollTop = f.scrollHeight; }");
      await sleep(500);
      const { result } = await chrome.send("Page.captureScreenshot", { format: "png" });
      writeFileSync(join(out, file), Buffer.from(result.data, "base64"));
      console.log(join(out, file));
    }
  } finally {
    web?.close();
    await chrome?.close();
    rmSync(dir, { recursive: true, force: true, maxRetries: 20 });
  }
}

const to = process.argv[2] && resolve(process.argv[2]);
await Promise.all(["en", "ru"].map((lang) => pictures(lang, to ? join(to, lang) : join(root, "docs", lang, "assets"))));
