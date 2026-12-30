// The search pane and the filter of the chats (src/web/assets/search.js, chats.js).
import assert from "node:assert/strict";
import { test } from "node:test";
import { Server, openTab, settle } from "./page.mjs";

const SCHEMA = { properties: { until: { type: "string", description: "not included" }, limit: { type: "integer" } } };

/// Answers a search when the test says so (`gate`), with `found` and `notes`.
class Found extends Server {
  chats = [
    { id: 10, name: "Ёлка", kind: "direct", members: 2, messages: 1, phones: "+375291234567", last: "2026-01-01 10:00:00" },
    { id: 20, name: "Family", kind: "group", members: 3, messages: 2, phones: "", last: "2026-01-01 09:00:00" },
  ];
  cut = null;

  async answer(url, body) {
    if (url === "/api/tools") {
      if (this.slow) await this.slow;
      return { tools: [{ name: "search", inputSchema: SCHEMA }] };
    }
    if (url === "/api/call/search") {
      const args = JSON.parse(body);
      this.asked.push({ tool: "search", args });
      if (this.gate) await this.gate(args);
      return { records: [{ chat: "Family", chat_id: 20, sender: "Bob", time: "2026-01-01 10:00:00", ts: 1, token: "5", type: "text", text: args.until ? "narrow" : "Я пришёл" }], cut: this.cut, next: null };
    }
    return super.answer(url, body);
  }
}

async function searched(text, server = new Found()) {
  const tab = await openTab({ server });
  const js = await tab.module("search.js");
  await js.startSearch(text);
  await settle();
  const main = tab.document.getElementById("main");
  const until = (date) => {
    const field = main.querySelector("form").elements.find((e) => e.getAttribute("name") === "until");
    field.value = date;
    main.querySelector("form").fire("change");
  };
  return { tab, server, js, main, until };
}

test("the words found are marked with ё and е alike", async () => {
  const { main } = await searched("пришел");
  assert.equal(main.querySelector("mark").textContent, "пришёл");
});

test("the forms of the words and the words with typos are marked too", async () => {
  const tab = await openTab();
  const { marked } = await tab.module("marks.js");
  const marks = (text, query, how) => marked(text, query, how).filter((x) => typeof x !== "string").map((x) => x.textContent);
  assert.deepEqual(marks("Выставил счёт, когда счетом", "счета", { forms: true }), ["счёт", "счетом"]);
  assert.deepEqual(marks("кот и коту, который", "кот", { forms: true }), ["кот", "коту"]);
  assert.deepEqual(marks("продаю гаражь", "гараж", { fuzzy: true }), ["гаражь"]);
  assert.deepEqual(marks("один два один", "один два", {}), ["один", "два", "один"]);
  assert.deepEqual(marks("a1", "\\d", { regex: true }), []);
  const text = marked("Выставил счёт!", "счета", { forms: true }).map((x) => x.textContent ?? x).join("");
  assert.equal(text, "Выставил счёт!", "the text stays whole");
});

test("a search that fails says in the language of the page what to look at", async () => {
  const server = new Found();
  const { tab, main } = await searched("x", server);
  server.gate = () => { throw new Error("no contact matches"); };
  const from = tab.document.createElement("input");
  from.setAttribute("name", "from");
  from.value = "Nobody";
  main.querySelector("form").append(from);
  main.querySelector("form").fire("change");
  await settle();
  assert.match(main.textContent, /no contact matches.*Check the filters "chat" and "from"/);
});

test("a list cut by the limit says so", async () => {
  const server = new Found();
  server.cut = { total: 71055, shown: 200 };
  const { main } = await searched("x", server);
  assert.match(main.textContent, /Shown 200 of 71055/);
});

test("the day chosen as the last one is searched too", async () => {
  const { server, until } = await searched("x");
  until("2026-12-31");
  await settle();
  assert.equal(server.calls("search").at(-1).until, "2027-01-01");
});

test("an older slower answer does not replace a newer one", async () => {
  const server = new Found();
  let release;
  server.gate = (args) => (args.until ? null : new Promise((ok) => { release = ok; }));
  const { main, until } = await searched("x", server);
  until("2026-01-01");
  await settle();
  assert.match(main.textContent, /narrow/);
  release();
  await settle();
  assert.match(main.textContent, /narrow/);
  assert.equal(main.querySelectorAll(".result").length, 1);
});

test("two quick searches, or a search and a chat, leave one pane", async () => {
  const server = new Found();
  let ready;
  server.slow = new Promise((ok) => { ready = ok; });
  const tab = await openTab({ server });
  const js = await tab.module("search.js");
  const main = tab.document.getElementById("main");
  js.startSearch("one");
  js.startSearch("two");
  ready();
  await settle();
  assert.deepEqual(main.querySelectorAll("h2").map((h) => h.textContent), ["two"]);
  const again = await openTab({ server: Object.assign(new Found(), { slow: new Promise((ok) => { ready = ok; }) }) });
  (await again.module("search.js")).startSearch("one");
  await (await again.module("messages.js")).openChat(server.chats[1]);
  ready();
  await settle();
  assert.deepEqual(again.document.getElementById("main").querySelectorAll("h2").map((h) => h.textContent), ["Family"]);
});

test("the chats are found by a name with ё and by a phone in any form", async () => {
  const tab = await openTab({ server: new Found() });
  const filter = tab.document.getElementById("chat-filter");
  const shown = (q) => {
    filter.value = q;
    filter.fire("input");
    return tab.document.querySelectorAll(".chat-name").map((e) => e.textContent);
  };
  for (const q of ["елка", "ЁЛКА", "80291234567", "0291234567", "+375 29 123-45-67", "1234"]) assert.deepEqual(shown(q), ["Ёлка"], q);
  assert.deepEqual(shown("80291234568"), []);
  assert.deepEqual(shown("fam"), ["Family"]);
  const meta = shown("") && tab.document.querySelectorAll(".chat-meta").map((e) => e.textContent);
  assert.match(meta[0], /1 message(?!s)/);
  assert.match(meta[1], /2 messages/);
});
