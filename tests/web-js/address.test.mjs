// The address of the page (spec 022 FR-023): a chat, a search or the address book opens when it changes.
import assert from "node:assert/strict";
import { test } from "node:test";
import { Server, openTab, settle } from "./page.mjs";

const chat = (id, name) => ({ id, name, kind: "group", members: 3, messages: 1, last: "2026-01-01 10:00:00" });

/// Two chats in the list, one more without messages only in the full list.
class Chats extends Server {
  chats = [chat(10, "Family"), chat(-72, "Old friends")];

  async answer(url, body) {
    if (url === "/api/tools") return { tools: [] };
    if (url.startsWith("/api/call/contacts") || url.startsWith("/api/call/search")) {
      this.asked.push({ tool: url.slice("/api/call/".length), args: JSON.parse(body) });
      return { records: [], next: null };
    }
    const d = await super.answer(url, body);
    if (url === "/api/call/chats" && JSON.parse(body).all) d.records.push({ ...chat(30, "Empty"), messages: 0 });
    return d;
  }
}

async function opened() {
  const tab = await openTab({ server: new Chats() });
  const go = async (hash) => {
    tab.names.window.location.hash = hash;
    tab.on.hashchange();
    await settle();
  };
  const title = () => tab.document.querySelector(".chat-title")?.textContent ?? null;
  return { tab, go, title };
}

test("a chat named by the address opens without a reload", async () => {
  const { tab, go, title } = await opened();
  assert.equal(title(), null);
  await go("#chat=10");
  assert.match(title(), /Family$/);
  await go("#chat=-72");
  assert.match(title(), /Old friends$/);
  const asked = tab.server.calls("messages").length;
  await go("#chat=-72");
  assert.equal(tab.server.calls("messages").length, asked, "the open chat is not loaded again");
});

test("a chat without messages is found in the full list, an unknown one is said to be so", async () => {
  const { tab, go, title } = await opened();
  await go("#chat=10");
  await go("#chat=30");
  assert.match(title(), /Empty$/);
  assert.ok(tab.document.getElementById("chat-all").checked);
  await go("#other");
  assert.match(title(), /Empty$/);
  await go("#chat=999");
  assert.equal(title(), null);
  assert.match(tab.document.getElementById("main").textContent, /no such chat/);
});

test("a new list of the chats does not take the owner back to the address", async () => {
  const { tab, go, title } = await opened();
  await go("#chat=10");
  tab.names.window.location.hash = "#chat=-72";
  await (await tab.module("chats.js")).loadChats();
  assert.match(title(), /Family$/);
});

test("the address book and a search open by the address", async () => {
  const { tab, go, title } = await opened();
  await go("#chat=10");
  await go("#search=" + encodeURIComponent("два слова"));
  assert.equal(tab.document.getElementById("search-text").value, "два слова");
  assert.equal(title(), null);
  await go("#contacts");
  assert.ok(tab.server.asked.some((c) => c.tool === "contacts"));
});

test("every view is an entry of the history, and Back goes through them to the first one", async () => {
  const { tab, go, title } = await opened();
  const js = await tab.module("messages.js");
  await js.openChat(chat(10, "Family"));
  await js.openChat(chat(-72, "Old friends"));
  await js.openChat(chat(-72, "Old friends"));
  tab.document.getElementById("contacts-open").fire("click");
  await settle();
  assert.deepEqual(tab.entries, ["", "#chat=10", "#chat=-72", "#contacts"]);
  await go("#chat=-72");
  assert.match(title(), /Old friends$/);
  await go("");
  assert.equal(title(), null);
  assert.ok(tab.document.getElementById("home"), "the first view again");
  assert.ok(!tab.document.body.classList.contains("in-chat"), "on a phone: the list of chats");
  assert.equal(tab.entries.length, 4, "Back adds nothing");
});

test("the filters of a search are in its address: Back and a new text keep them", async () => {
  const { tab, go } = await opened();
  tab.server.answer = async function (url, body) {
    if (url === "/api/tools") return { tools: [{ name: "search", inputSchema: { properties: { from: { type: "string" }, forms: { type: "boolean" }, since: { type: "string" } } } }] };
    return Object.getPrototypeOf(this).answer.call(this, url, body);
  };
  const field = (name) => tab.document.querySelector(".search-filters").elements.find((e) => e.name === name);
  await go("#search=one");
  field("from").value = "Anna B";
  field("forms").checked = true;
  field("forms").fire("change");
  await settle();
  const address = "#search=one&from=Anna%20B&forms=1";
  assert.equal(tab.entries.at(-1), address, "in the same entry of the history");
  await go("#chat=10");
  await go(address);
  assert.equal(tab.document.getElementById("search-text").value, "one");
  assert.deepEqual(tab.server.calls("search").at(-1), { text: "one", from: "Anna B", forms: true, offset: 0, page: 100 });
  tab.document.getElementById("search-text").value = "two";
  tab.document.getElementById("search-form").fire("submit");
  await settle();
  assert.equal(field("from").value, "Anna B");
  assert.equal(tab.server.calls("search").at(-1).text, "two");
  await go("#search=x&since=2026-01-31");
  assert.deepEqual(tab.server.calls("search").at(-1), { text: "x", since: "2026-01-31", offset: 0, page: 100 });
});

test("a search typed into the address with a percent sign opens", async () => {
  const { tab, go } = await opened();
  await go("#search=100%");
  assert.equal(tab.document.getElementById("search-text").value, "100%");
});

test("another language shows in the open chat", async () => {
  const { tab, go } = await opened();
  await go("#chat=10");
  const select = tab.document.getElementById("lang");
  select.value = "ru";
  select.fire("change");
  await settle();
  assert.match(tab.document.querySelector(".chat-head").textContent, /Family.*3 участн.*Выгрузить/);
});
