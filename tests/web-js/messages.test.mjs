// The messages of a chat (src/web/assets/messages.js): paging, reactions, live messages.
import assert from "node:assert/strict";
import { test } from "node:test";
import { Server, openTab, settle } from "./page.mjs";

const CHAT = { id: 10, name: "Family", kind: "group", members: 3 };
const START = 1_765_000_000_000;

const time = (ts) => new Date(ts).toISOString().slice(0, 19).replace("T", " ");
const message = (n, ts, more = {}) => ({
  time: time(ts), ts, chat_id: 10, outgoing: false, sender: "Bob", sender_id: 3, type: "text", text: "m" + n,
  token: String(n), ...more,
});
const reaction = (n, ts, target, sender = "Alice") => message(n, ts, { type: "reaction", text: "reaction to message " + target, sender });

/// `n` messages, `same` of them at each time, a minute apart.
const messages = (n, same = 1) => Array.from({ length: n }, (_, i) => message(1000 + i, START + Math.floor(i / same) * 60_000));

/// The tokens of the messages shown, from the top.
const shown = (tab) => tab.feed().querySelectorAll(".msg").map((e) => e.getAttribute("data-key").slice(1));
const tokens = (list) => list.filter((m) => m.type !== "reaction").map((m) => m.token);
const nodeOf = (tab, token) => tab.feed().querySelector(`[data-key="t${token}"]`);
const reactors = (tab, token) => nodeOf(tab, token).querySelectorAll(".reactor").map((b) => b.textContent);

/// A tab with the chat open on `history` (at the message `at`).
async function openOn(history, at = null) {
  const server = new Server();
  server.history = history;
  const tab = await openTab({ server });
  const js = await tab.module("messages.js");
  await js.openChat(CHAT, at);
  return { tab, server, js };
}

/// Scrolls to an end (`up` or down) until nothing more is asked for.
async function scroll(tab, up) {
  for (let i = 0; i < 100; i++) {
    const before = tab.server.asked.length;
    tab.feed().scrollTop = up ? 0 : tab.feed().scrollHeight;
    tab.feed().fire("scroll");
    await settle();
    if (tab.server.asked.length === before) return;
  }
  assert.fail("the page never stops asking for more");
}

for (const same of [1, 3, 7, 100, 150]) {
  test(`older pages lose and repeat nothing, ${same} messages of the same millisecond`, async () => {
    const history = messages(450, same);
    const { tab } = await openOn(history);
    assert.deepEqual(shown(tab), tokens(history).slice(-100), "opens at the newest");
    await scroll(tab, true);
    assert.deepEqual(shown(tab), tokens(history));
  });

  test(`from a found message both ways, ${same} messages of the same millisecond`, async () => {
    const history = messages(450, same);
    const hit = history[220];
    const { tab } = await openOn(history, { time: hit.time, ts: hit.ts, token: hit.token });
    if (same < 100) assert.ok(nodeOf(tab, hit.token).classList.contains("hit"), "the found message is marked");
    await scroll(tab, false);
    await scroll(tab, true);
    assert.deepEqual(shown(tab), tokens(history));
  });
}

test("the place in the chat stays when older messages come above it", async () => {
  const { tab } = await openOn(messages(300));
  const feed = tab.feed();
  feed.scrollTop = 100;
  const below = feed.scrollHeight - feed.scrollTop;
  feed.fire("scroll");
  await settle();
  // the page has the first message shown already
  assert.equal(shown(tab).length, 199);
  assert.equal(feed.scrollHeight - feed.scrollTop, below);
});

test("a picture that loads late moves neither what the owner reads nor the end of the chat", async () => {
  const { tab } = await openOn(messages(300));
  const feed = tab.feed();
  const node = (n) => nodeOf(tab, String(1000 + n));
  const top = (n) => node(n).getBoundingClientRect().top;
  // at the end: a photo of the last screen gets its height
  node(298).tall = 320;
  tab.resized();
  assert.equal(feed.scrollTop, feed.scrollHeight - feed.clientHeight, "still at the end");
  feed.scrollTop = 900;
  feed.fire("scroll");
  await settle();
  const read = top(250);
  node(210).tall = 320;
  tab.resized();
  assert.equal(top(250), read, "above what is read");
  node(290).tall = 320;
  tab.resized();
  assert.equal(top(250), read, "below it");
});

test("the message found stays in its place while the pictures after it load, until the owner scrolls", async () => {
  const history = messages(300);
  const hit = history[297];
  const { tab } = await openOn(history, { time: hit.time, ts: hit.ts, token: hit.token });
  const feed = tab.feed();
  feed.scrollTop = feed.scrollHeight;
  feed.fire("scroll");
  await settle();
  const top = () => nodeOf(tab, hit.token).getBoundingClientRect().top;
  const was = top();
  nodeOf(tab, "1299").tall = 900;
  tab.resized();
  assert.equal(top(), was);
  feed.fire("wheel");
  feed.scrollTop = feed.scrollHeight;
  feed.fire("scroll");
  nodeOf(tab, "1299").tall = 1200;
  tab.resized();
  assert.equal(feed.scrollTop, feed.scrollHeight - feed.clientHeight, "the owner went to the end");
});

test("new messages below are told of, last in the feed, until the owner is there", async () => {
  const { tab, js } = await openOn(messages(100));
  const feed = tab.feed();
  const button = () => feed.querySelector(".notice");
  js.appendLive(message(5000, START + 1e9));
  assert.equal(button(), null, "at the end they are seen");
  feed.scrollTop = 500;
  feed.fire("scroll");
  js.appendLive(message(5001, START + 1e9 + 1));
  js.appendLive(message(5002, START + 1e9 + 2));
  assert.equal(feed.querySelectorAll(".notice").length, 1);
  assert.equal(feed.childNodes.at(-1), button());
  feed.scrollTop = feed.scrollHeight;
  feed.fire("scroll");
  assert.equal(button(), null);
  feed.scrollTop = 500;
  feed.fire("scroll");
  js.appendLive(message(5003, START + 1e9 + 3));
  button().fire("click");
  assert.equal(button(), null);
  assert.equal(feed.scrollTop, feed.scrollHeight - feed.clientHeight);
});

test("the days are named once each, above their first message", async () => {
  const history = Array.from({ length: 240 }, (_, i) => message(1000 + i, START + i * 3600_000));
  const { tab } = await openOn(history);
  await scroll(tab, true);
  const days = [];
  let day = "";
  for (const n of tab.feed().childNodes) {
    if (n.className === "day") days.push((day = n.textContent));
    else assert.equal(history.find((m) => "t" + m.token === n.getAttribute("data-key")).time.slice(0, 10), day);
  }
  assert.deepEqual(days, [...new Set(history.map((m) => m.time.slice(0, 10)))]);
});

test("a page of nothing but reactions does not end the chat", async () => {
  // a popular post: 250 reactions after the old messages and before the new ones, and 250 at the end
  const old = messages(150);
  const later = (n, i) => START + 1_000_000_000 * n + i * 1000;
  const wave = (n) => Array.from({ length: 250 }, (_, i) => reaction(5000 * n + i, later(n, i), "1149", "P" + i));
  const fresh = Array.from({ length: 150 }, (_, i) => message(2000 + i, later(2, i)));
  const history = [...old, ...wave(1), ...fresh, ...wave(3)];
  const { tab } = await openOn(history);
  assert.ok(shown(tab).length > 0, "opens with messages");
  await scroll(tab, true);
  assert.deepEqual(shown(tab), tokens(history));
  const from = await openOn(history, { time: old[10].time, ts: old[10].ts, token: old[10].token });
  await scroll(from.tab, false);
  await scroll(from.tab, true);
  assert.deepEqual(shown(from.tab), tokens(history));
});

test("thousands of reactions in a row do not end the chat either", async () => {
  const later = (n, i) => START + 1_000_000_000 * n + i * 1000;
  // more than two of the largest pages, some of them of one time
  const wave = Array.from({ length: 2500 }, (_, i) => reaction(5000 + i, later(1, Math.floor(i / 3)), "1149", "P" + i));
  const history = [...messages(150), ...wave, ...Array.from({ length: 150 }, (_, i) => message(2000 + i, later(2, i)))];
  const { tab } = await openOn(history);
  await scroll(tab, true);
  assert.deepEqual(shown(tab), tokens(history));
  assert.equal(new Set(reactors(tab, "1149")).size, 2500, "every reaction is there");
  const hit = history[10];
  const from = await openOn(history, { time: hit.time, ts: hit.ts, token: hit.token });
  await scroll(from.tab, false);
  assert.deepEqual(shown(from.tab), tokens(history));
  assert.equal(reactors(from.tab, "1149").length, 2500);
  // a chat that ends with them opens with its messages
  const last = await openOn([...messages(150), ...wave]);
  assert.ok(shown(last.tab).length > 0);
  // more of one time than the largest page: the paging ends, it does not go round
  const stuck = await openOn([...messages(5), ...Array.from({ length: 1200 }, (_, i) => reaction(5000 + i, later(1, 0), "1004", "P" + i))]);
  await scroll(stuck.tab, true);
});

test("a reaction shows under its message whether it comes before, with or after it, once", async () => {
  const history = messages(250);
  const first = history[0].token;
  const middle = history[140].token;
  // the reactions to the first message are in the newest page, long before the message is loaded
  history.push(reaction(9001, START + 249 * 60_000, first), reaction(9002, START + 249 * 60_000, first, "Carol"));
  const { tab, js } = await openOn(history);
  assert.equal(tab.feed().querySelectorAll(".reactions").length, 0);
  // the live update brings one of them again
  js.appendLive(history.find((m) => m.token === "9001"));
  js.appendLive(reaction(9003, START + 250 * 60_000, middle));
  await scroll(tab, true);
  assert.deepEqual(reactors(tab, first), ["Alice", "Carol"]);
  assert.deepEqual(reactors(tab, middle), ["Alice"]);
  // after the message, twice
  js.appendLive(reaction(9004, START + 251 * 60_000, middle, "Bob"));
  js.appendLive(reaction(9004, START + 251 * 60_000, middle, "Bob"));
  assert.deepEqual(reactors(tab, middle), ["Alice", "Bob"]);
  assert.equal(nodeOf(tab, middle).querySelectorAll(".reactions").length, 1);
  assert.deepEqual(shown(tab), tokens(history), "a reaction is no message");
});

test("a deletion keeps the message, its mark and its reactions", async () => {
  const history = [...messages(3), reaction(9001, START + 600_000, "1001")];
  const { tab, js } = await openOn(history);
  js.markDeleted({ chat_id: 10, token: "1001", time: "2026-01-01 10:00:00", deleted_for: "everyone" });
  js.markDeleted({ chat_id: 11, token: "1002", time: "2026-01-01 10:00:00", deleted_for: "everyone" });
  assert.deepEqual(shown(tab), ["1000", "1001", "1002"]);
  assert.match(nodeOf(tab, "1001").querySelector(".deleted").textContent, /2026-01-01 10:00:00, for everyone/);
  assert.match(nodeOf(tab, "1001").textContent, /m1001/);
  assert.deepEqual(reactors(tab, "1001"), ["Alice"]);
  assert.equal(nodeOf(tab, "1002").querySelector(".deleted"), null, "another chat");
});

test("live messages come at the end, once, and only into their chat", async () => {
  const history = messages(150);
  const { tab, js } = await openOn(history);
  const feed = tab.feed();
  const next = message(3000, START + 200 * 60_000);
  assert.equal(js.appendLive(next), true);
  assert.equal(js.appendLive(next), true);
  assert.equal(js.appendLive(message(3001, START, { chat_id: 11 })), false);
  assert.deepEqual(shown(tab).slice(-2), ["1149", "3000"]);
  assert.equal(shown(tab).length, 101);
  assert.equal(feed.scrollTop, feed.scrollHeight - feed.clientHeight, "at the end the page follows");
  feed.scrollTop = 300;
  js.appendLive(message(3002, START + 201 * 60_000));
  assert.equal(feed.scrollTop, 300, "the owner reads above: the page stays");
  feed.querySelector(".notice").fire("click");
  assert.equal(feed.querySelector(".notice"), null);
  assert.equal(feed.scrollTop, feed.scrollHeight - feed.clientHeight);
});

test("a live message while older ones are shown leaves no gap", async () => {
  const history = messages(450);
  const hit = history[100];
  const { tab, js } = await openOn(history, { time: hit.time, ts: hit.ts, token: hit.token });
  const next = message(3000, START + 500 * 60_000);
  history.push(next);
  js.appendLive(next);
  await scroll(tab, false);
  await scroll(tab, true);
  assert.deepEqual(shown(tab), tokens(history));
});

test("after a found message near the end live messages come at once", async () => {
  const history = messages(20);
  const { tab, js } = await openOn(history, { time: history[15].time, ts: history[15].ts, token: history[15].token });
  js.appendLive(message(3000, START + 500 * 60_000));
  assert.deepEqual(shown(tab), [...tokens(history), "3000"]);
});

test("a live message while the chat opens is not lost and comes last", async () => {
  const history = messages(150);
  const hit = history[140];
  for (const at of [null, { time: hit.time, ts: hit.ts, token: hit.token }]) {
    const { tab, server, js } = await openOn(history);
    let go;
    const next = message(3000, START + 500 * 60_000);
    // the server has read its answer without the message, the event comes before the answer
    const read = server.messages.bind(server);
    server.messages = (a) => {
      const d = read(a);
      if (!go && (at === null || a.since)) {
        go = true;
        server.history = [...history, next];
        js.appendLive(next);
      }
      return d;
    };
    await js.openChat(CHAT, at);
    assert.deepEqual(shown(tab).slice(-3), ["1148", "1149", "3000"]);
  }
});

test("a live edit changes the message in place", async () => {
  const history = [...messages(3), reaction(9001, START + 600_000, "1001")];
  const { tab, js } = await openOn(history);
  // an edit is an event of its own that names the message it changes
  const edit = (n, of) => message(n, START + 900_000, { event: "edited", edit_of: of, edited: true, text: "new text" });
  assert.equal(js.appendLive(edit(3000, "1001")), true);
  assert.deepEqual(shown(tab), ["1000", "1001", "1002"]);
  assert.match(nodeOf(tab, "1001").textContent, /new text/);
  assert.match(nodeOf(tab, "1001").querySelector(".meta").textContent, /edited/);
  assert.equal(nodeOf(tab, "1001").querySelector(".meta").getAttribute("title"), history[1].time);
  assert.deepEqual(reactors(tab, "1001"), ["Alice"]);
  // of a message that is not loaded: nothing to change
  js.appendLive(edit(3001, "777"));
  assert.deepEqual(shown(tab), ["1000", "1001", "1002"]);
});

test("an empty chat says so until a message comes", async () => {
  const { tab, js } = await openOn([]);
  const empty = () => tab.feed().querySelectorAll(".empty").map((e) => e.textContent);
  assert.deepEqual(empty(), ["No messages in this chat."]);
  await js.refreshNewer();
  assert.deepEqual(empty(), ["No messages in this chat."], "said once");
  js.appendLive(message(1, START));
  assert.deepEqual(empty(), []);
  assert.deepEqual(shown(tab), ["1"]);
});

test("a changed copy brings what is new, more than a page of it too", async () => {
  const history = [];
  const { tab, js } = await openOn(history);
  history.push(...messages(30));
  await js.refreshNewer();
  assert.deepEqual(shown(tab), tokens(history));
  assert.equal(tab.feed().querySelector(".empty"), null);
  history.push(...Array.from({ length: 250 }, (_, i) => message(4000 + i, START + (100 + i) * 60_000)));
  await js.refreshNewer();
  await scroll(tab, false);
  assert.deepEqual(shown(tab), tokens(history));
});

test("a chat opened while another one loads gets only its own messages", async () => {
  const history = messages(300);
  history.push(...Array.from({ length: 5 }, (_, i) => message(7000 + i, START + i, { chat_id: 11 })));
  const { tab, server, js } = await openOn(history);
  let go;
  const wait = new Promise((ok) => { go = ok; });
  server.gate = (a) => (a.chat === "10" ? wait : null);
  const slow = js.openChat(CHAT, { time: history[100].time, ts: history[100].ts, token: history[100].token });
  await js.openChat({ ...CHAT, id: 11 });
  go();
  await slow;
  assert.deepEqual(shown(tab), ["7000", "7001", "7002", "7003", "7004"]);
});

test("a history text is never markup", async () => {
  const { tab } = await openOn([message(1, START, { text: "<b>x</b> https://example.org/a?b=1 end", sender: "<i>" })]);
  const n = nodeOf(tab, "1");
  assert.equal(n.querySelector("b"), null);
  assert.match(n.textContent, /<b>x<\/b> https:\/\/example\.org\/a\?b=1 end/);
  assert.equal(n.querySelector("a").getAttribute("href"), "https://example.org/a?b=1");
  assert.equal(n.querySelector("a").getAttribute("rel"), "noopener noreferrer");
});
