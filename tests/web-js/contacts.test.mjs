// The address book and the card of a person (src/web/assets/contacts.js, people.js).
import assert from "node:assert/strict";
import { test } from "node:test";
import { Server, openTab, settle } from "./page.mjs";

/// A server with `people`, `contacts` in pages of 100, and the avatars the copy kept.
class Book extends Server {
  avatars = [];
  people = Array.from({ length: 250 }, (_, i) => ({
    id: i + 2, name: "Person " + (i + 2), phone: i === 0 ? "" : "+375 29 " + (1000 + i), client_name: "", birthday: "", in_address_book: i < 240,
  }));

  async answer(url, body) {
    if (url.startsWith("/api/avatars/")) return { avatars: this.avatars, saved: this.saved };
    const { id, grep, offset = 0 } = body ? JSON.parse(body) : {};
    if (url === "/api/call/contacts") {
      if (this.gate) await this.gate(grep);
      const rows = this.people.filter((c) => (id === undefined || c.id === id) && (!grep || c.name.includes(grep)));
      return { records: rows.slice(offset, offset + 100), next: rows.length > offset + 100 ? { offset: offset + 100 } : null };
    }
    if (/\/(stats|calls)$/.test(url)) return { records: [], next: null };
    return super.answer(url, body);
  }
}

async function book() {
  const server = new Book();
  const tab = await openTab({ server });
  const main = tab.document.getElementById("main");
  tab.document.getElementById("contacts-open").fire("click");
  await settle();
  const names = () => main.querySelectorAll(".person-name").map((e) => e.textContent);
  const files = () => main.querySelector(".contacts-files").querySelectorAll("a").map((a) => a.getAttribute("href"));
  const type = (text) => {
    const input = main.querySelector(".contacts-find");
    input.value = text;
    input.fire("input");
    return tab.timers.pop().f();
  };
  return { server, tab, main, names, files, type };
}

test("the address book is shown in parts, everyone on request", async () => {
  const { tab, main, names, files } = await book();
  assert.equal(tab.names.window.location.hash, "#contacts");
  assert.equal(names().length, 200);
  assert.match(main.textContent, /Contacts: 240, without a phone \(not in the vCard\): 1/);
  main.querySelector(".more").fire("click");
  assert.equal(names().length, 240);
  assert.equal(new Set(names()).size, 240);
  assert.equal(main.querySelector(".more"), null);
  assert.deepEqual(files(), ["/contacts.vcf", "/contacts.csv"]);
  const [all, photos] = main.querySelectorAll("input").filter((e) => e.getAttribute("type") === "checkbox");
  photos.checked = true;
  photos.fire("change");
  all.checked = true;
  all.fire("change");
  await settle();
  assert.match(main.textContent, /Contacts: 250/);
  assert.deepEqual(files(), ["/contacts.vcf?all=1&photos=1", "/contacts.csv?all=1"]);
});

test("a search narrows the list and the files, a late answer changes nothing", async () => {
  const { server, main, names, files, type } = await book();
  let late;
  server.gate = (grep) => (grep === "Person 2" ? new Promise((ok) => { late = ok; }) : null);
  type("Person 2");
  assert.deepEqual(files(), [], "no file of what is no longer shown");
  await settle();
  type("Person 77");
  await settle();
  assert.deepEqual(names(), ["Person 77"]);
  late();
  await settle();
  assert.deepEqual(names(), ["Person 77"]);
  assert.deepEqual(files(), ["/contacts.vcf?grep=Person%2077", "/contacts.csv?grep=Person%2077"]);
  type("nobody");
  await settle();
  assert.match(main.textContent, /Nothing found/);
  assert.deepEqual(files(), []);
});

test("the card has the phone as a link, the vCard and only the earlier avatars", async () => {
  const { server, tab, main } = await book();
  const card = async (n) => {
    main.querySelectorAll(".person")[n].fire("click");
    await settle();
    return tab.document.getElementById("people");
  };
  let d = await card(1);
  const links = d.querySelectorAll("a").map((a) => [a.getAttribute("href"), a.textContent]);
  assert.deepEqual(links, [["tel:+375291001", "+375 29 1001"], ["/contacts.vcf?id=3&photos=1", "Download the vCard"]]);
  assert.equal(d.querySelector(".kept"), null);
  server.avatars = [{ n: 1, added: "2026-12-01 10:00:00" }];
  d = await card(0);
  assert.equal(d.querySelectorAll("a").length, 0, "no phone, no file");
  assert.match(d.textContent, /Earlier avatars in the backup copy: 1/);
  assert.doesNotMatch(d.textContent, /last avatar saved/);
  // Viber has none now: the big one is the last of the copy
  server.saved = "2026-12-02 10:00:00";
  server.avatars = [];
  d = await card(1);
  assert.match(d.textContent, /The last avatar saved, of 2026-12-02/);
  d.querySelector(".big-photo").fire("click");
  assert.match(tab.document.getElementById("photo").textContent, /The last avatar saved, of 2026-12-02 10:00:00/);
});

test("the card of a person without common chats has no word null", async () => {
  const { tab } = await book();
  await (await tab.module("people.js")).openPerson(3, { name: "Person 3" });
  await settle();
  const card = tab.document.getElementById("people");
  assert.match(card.textContent, /Person 3/);
  assert.doesNotMatch(card.textContent, /null/);
});
