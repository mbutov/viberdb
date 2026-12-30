// The live updates (src/web/assets/live.js) with several tabs of one browser: one asks, the others hear.
import assert from "node:assert/strict";
import { test } from "node:test";
import { Browser, Server, openTab, settle } from "./page.mjs";

const CHAT = { id: 10, name: "Family", kind: "group", members: 3 };
const message = (n, more = {}) => ({
  event: "message", cursor: n + ".0.0", time: "2026-01-01 10:00:0" + n, ts: 1_765_000_000_000 + n, chat_id: 10,
  outgoing: false, sender: "Bob", type: "text", text: "m" + n, token: String(n), ...more,
});
const shown = (tab) => tab.feed().querySelectorAll(".msg").map((e) => e.getAttribute("data-key").slice(1));

/// `n` tabs of one browser, each with the chat open.
async function tabsOn(server, n) {
  const browser = new Browser();
  const tabs = [];
  for (let i = 0; i < n; i++) tabs.push(await openChatTab(server, browser));
  return { browser, tabs };
}

async function openChatTab(server, browser) {
  const tab = await openTab({ server, browser });
  await (await tab.module("messages.js")).openChat(CHAT);
  return tab;
}

test("one tab asks for events, every tab shows them once", async () => {
  const server = new Server();
  const { tabs } = await tabsOn(server, 3);
  assert.equal(server.held.events.length, 1, "one long poll for the browser");
  assert.equal(server.held.events[0].args.after, "0.0.0");
  server.held.events.shift().answer({ records: [message(1), message(2)], cursor: "2.0.0", next: null });
  await settle();
  for (const tab of tabs) {
    assert.deepEqual(shown(tab), ["1", "2"]);
    const row = tab.document.querySelector(".chat");
    assert.match(row.textContent, /m2.*3 messages/, "the list of chats too");
  }
  assert.equal(server.held.events.length, 1);
  assert.equal(server.held.events[0].args.after, "2.0.0");
});

test("when the tab that asks closes, the next one goes on from what it heard", async () => {
  const server = new Server();
  const { browser, tabs: [first, second] } = await tabsOn(server, 2);
  server.held.events.shift().answer({ records: [message(1)], cursor: "1.0.0", next: null });
  await settle();
  browser.close(first);
  await settle();
  assert.equal(server.held.events.length, 2, "the poll of the closed tab and the one of the next");
  assert.equal(server.held.events[1].args.after, "1.0.0");
  server.held.events[1].answer({ records: [message(2)], cursor: "2.0.0", next: null });
  await settle();
  assert.deepEqual(shown(second), ["1", "2"]);
  assert.deepEqual(shown(first), ["1"]);
});

test("without locks every tab asks by itself", async () => {
  const server = new Server();
  const browser = new Browser();
  browser.locksOf = () => undefined;
  await openChatTab(server, browser);
  await openChatTab(server, browser);
  assert.equal(server.held.events.length, 2);
});

test("an error or an empty answer at once does not make the tab ask without a pause", async () => {
  const server = new Server();
  const { tabs: [tab] } = await tabsOn(server, 1);
  for (const answer of [(p) => p.fail(new Error("gone")), (p) => p.answer({ records: [], cursor: "0.0.0", next: null })]) {
    answer(server.held.events.shift());
    await settle();
    assert.equal(server.held.events.length, 0);
    assert.equal(tab.timers.at(-1).ms, 5000);
    tab.timers.pop().f();
    await settle();
    assert.equal(server.held.events.length, 1);
  }
});

test("with a backup copy one tab waits for a change and all load what is new", async () => {
  const server = new Server();
  server.source = "backup";
  server.history = [message(1)];
  const { tabs } = await tabsOn(server, 2);
  assert.deepEqual(server.held.state.map((p) => p.args), [0], "one tab asks");
  server.held.state.shift().answer({ info: null, copy: null, changed: 100 });
  await settle();
  assert.deepEqual(server.held.state.map((p) => p.args), [100]);
  server.history.push(message(2));
  server.held.state.shift().answer({ info: null, copy: null, changed: 200 });
  await settle();
  for (const tab of tabs) assert.deepEqual(shown(tab), ["1", "2"]);
});

test("a change of the copy leaves the list of chats where it was and tells of the messages below", async () => {
  const server = new Server();
  server.source = "backup";
  server.chats = Array.from({ length: 60 }, (_, i) => ({ id: 10 + i, name: "Chat " + i, kind: "group", members: 3, messages: 1, last: "2026-01-01 10:00:00" }));
  server.history = Array.from({ length: 60 }, (_, i) => message(100 + i));
  const { tabs: [tab] } = await tabsOn(server, 1);
  server.held.state.shift().answer({ info: null, copy: null, changed: 100 });
  await settle();
  const list = tab.document.getElementById("chat-list");
  list.scrollTop = 300;
  tab.document.querySelector('[data-id="30"]').focus();
  tab.feed().scrollTop = 300;
  tab.feed().fire("scroll");
  server.history.push(message(900));
  server.held.state.shift().answer({ info: null, copy: null, changed: 200 });
  await settle();
  assert.equal(list.scrollTop, 300);
  assert.equal(tab.document.activeElement.dataset.id, "30");
  assert.equal(shown(tab).at(-1), "900");
  assert.equal(tab.feed().scrollTop, 300);
  assert.ok(tab.feed().querySelector(".notice"));
});

test("with a backup copy an edit, a deletion, a reaction taken back and a message gone show in the open chat", async () => {
  const server = new Server();
  server.source = "backup";
  const reaction = message(8, { type: "reaction", text: "reaction to message 2", sender: "Alice" });
  server.history = [message(1), message(2), message(3), message(4), reaction];
  const { tabs } = await tabsOn(server, 2);
  const change = async (at) => {
    server.held.state.shift().answer({ info: null, copy: null, changed: at });
    await settle();
  };
  const node = (tab, n) => tab.feed().querySelector(`[data-key="t${n}"]`);
  await change(100);
  const same = tabs.map((tab) => node(tab, 1));
  assert.ok(tabs.every((tab) => node(tab, 2).querySelector(".reactor")));
  server.history = [message(1), message(2, { text: "new text", edited: true }),
    message(3, { deleted_in_viber: "2026-01-01 11:00:00", deleted_for: "me" }), message(5)];
  await change(200);
  for (const [i, tab] of tabs.entries()) {
    assert.deepEqual(shown(tab), ["1", "2", "3", "5"]);
    assert.match(node(tab, 2).textContent, /new text.*edited/);
    assert.equal(node(tab, 2).querySelector(".reactor"), null);
    assert.match(node(tab, 3).querySelector(".deleted").textContent, /11:00:00/);
    assert.equal(node(tab, 1), same[i], "what did not change stays, a voice message goes on playing");
  }
  // while a page of older messages loads, the change waits for it
  server.history = Array.from({ length: 150 }, (_, i) => message(100 + i));
  const tab = await openChatTab(server, new Browser());
  let go;
  server.gate = (a) => (a.until ? new Promise((ok) => { go = ok; }) : null);
  tab.feed().scrollTop = 0;
  tab.feed().fire("scroll");
  await settle();
  server.history = server.history.map((m) => (m.token === "249" ? { ...m, text: "changed" } : m));
  const js = await tab.module("messages.js");
  await js.refreshShown();
  assert.doesNotMatch(node(tab, 249).textContent, /changed/);
  server.gate = null;
  go();
  await settle();
  assert.match(node(tab, 249).textContent, /changed/);
  assert.equal(shown(tab).length, 150);
});

test("a tab opened later notices the first change it hears of", async () => {
  const server = new Server();
  server.source = "backup";
  server.history = [message(1)];
  const { browser } = await tabsOn(server, 1);
  server.held.state.shift().answer({ info: null, copy: null, changed: 100 });
  await settle();
  // it has not heard the answer with 100
  const late = await openChatTab(server, browser);
  assert.deepEqual(shown(late), ["1"]);
  server.history.push(message(2));
  server.held.state.shift().answer({ info: null, copy: null, changed: 200 });
  await settle();
  assert.deepEqual(shown(late), ["1", "2"]);
  const asked = server.calls("messages").length;
  // the same state again (the wait of a minute ended): nothing to load
  server.held.state.shift().answer({ info: null, copy: null, changed: 200 });
  await settle();
  assert.equal(server.calls("messages").length, asked);
});
