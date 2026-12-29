// How far an export is (src/web/assets/export.js): the line under the header, by the id posted with the form.
import assert from "node:assert/strict";
import { test } from "node:test";
import { Server, openTab, settle } from "./page.mjs";

/// A server that answers `/api/export/<id>` with `phase` (null: it knows no such export).
class Exports extends Server {
  phase = null;
  ids = [];

  async answer(url, body) {
    if (!url.startsWith("/api/export/")) return super.answer(url, body);
    this.ids.push(url.slice("/api/export/".length));
    if (!this.phase) throw new Error("no answer");
    return this.phase;
  }
}

/// A tab with the form of an export posted: the line shown, and the next question of the page.
async function posted(language = "en") {
  const server = new Exports();
  const tab = await openTab({ server, language });
  const form = (await tab.module("messages.js")).exportOf([10]);
  const bar = tab.document.getElementById("export-state");
  assert.ok(bar.hidden);
  const submit = () => {
    form.fire("submit");
    return form.querySelector('[name="id"]').value;
  };
  const id = submit();
  const next = async (phase) => {
    server.phase = phase;
    tab.timers.pop().f();
    await settle();
    return bar.textContent;
  };
  return { server, tab, bar, id, next, submit };
}

test("the page says how far the export is, to its end", async () => {
  const { server, tab, bar, id, next } = await posted();
  assert.match(id, /^[0-9a-f]{32}$/);
  assert.match(bar.textContent, /opening the history/);
  const at = { phase: "messages", chat: 1, chats: 2, done: 0, of: 0, files: 0 };
  assert.match(await next(at), /chat 1 of 2, reading the messages/);
  assert.match(await next({ ...at, done: 5, of: 9, files: 3 }), /messages 5 of 9, files 3/);
  assert.match(await next({ ...at, phase: "pages", done: 9, of: 9 }), /writing the pages of 9 messages/);
  assert.match(await next({ phase: "download", done: 4, of: 7 }), /files 4 of 7/);
  const timers = tab.timers.length - 1;
  assert.match(await next({ phase: "done" }), /downloaded/);
  assert.equal(tab.timers.length, timers, "nothing more is asked");
  assert.deepEqual([...new Set(server.ids)], [id]);
  bar.querySelector("button").fire("click");
  assert.ok(bar.hidden);
});

test("a failure is shown with its reason, in the language of the page", async () => {
  const { bar, next } = await posted("ru");
  assert.match(await next({ phase: "failed", error: "no chat matches" }), /Выгрузить не удалось: no chat matches/);
  assert.ok(bar.querySelector(".error"));
});

test("a stopped export, and a server that does not answer for long", async () => {
  assert.match(await (await posted()).next({ phase: "stopped" }), /stopped/);
  const { tab, bar, next } = await posted();
  for (let i = 0; i < 15; i++) assert.match(await next(null), /opening the history/, "one miss is not the end");
  const timers = tab.timers.length - 1;
  assert.match(await next(null), /does not answer/);
  assert.ok(bar.querySelector(".error"));
  assert.equal(tab.timers.length, timers);
});

test("a second export takes the line of the first", async () => {
  const { server, tab, id, next, submit } = await posted();
  const first = tab.timers.pop();
  const second = submit();
  assert.notEqual(second, id);
  first.f();
  await settle();
  assert.deepEqual(server.ids, [], "the first one is not asked about");
  await next({ phase: "open" });
  assert.deepEqual(server.ids, [second]);
});

test("the export is cancelled by its button", async () => {
  const { server, tab, bar, id, next, submit } = await posted();
  const button = bar.querySelector("button");
  assert.equal(button.textContent, "Cancel the export");
  await next({ phase: "download", done: 4, of: 7 });
  assert.equal(bar.querySelector("button"), button, "a new text leaves the button in place");
  button.fire("click");
  await settle();
  assert.deepEqual(server.ids.slice(-1), [id + "/stop"]);
  assert.match(await next({ phase: "stopped" }), /stopped.*Close/);
  bar.querySelector("button").fire("click");
  assert.ok(bar.hidden);
  // the button of the next export is that export's
  const second = submit();
  bar.querySelector("button").fire("click");
  await settle();
  assert.deepEqual(server.ids.slice(-1), [second + "/stop"]);
  assert.ok(tab);
});
