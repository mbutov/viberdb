// What a message shows (src/web/assets/body.js): links, sizes, a video without a thumbnail.
import assert from "node:assert/strict";
import { test } from "node:test";
import { openTab, settle } from "./page.mjs";

const of = async (m) => {
  const tab = await openTab();
  const box = tab.document.createElement("div");
  box.append(...(await tab.module("body.js")).body({ chat_id: 10, ts: 1, token: "5", ...m }));
  return box;
};
const links = async (text) => (await of({ type: "text", text })).querySelectorAll("a").map((a) => a.getAttribute("href"));

test("an address ends before the punctuation around it", async () => {
  assert.deepEqual(await links("see https://a.b/c, http://d.e/f."), ["https://a.b/c", "http://d.e/f"]);
  assert.deepEqual(await links("(https://en.wikipedia.org/wiki/Rust_(language))"), ["https://en.wikipedia.org/wiki/Rust_(language)"]);
  assert.deepEqual(await links("«https://a.b/x?y=[1]»!"), ["https://a.b/x?y=[1]"]);
  const text = "(https://a.b/c).\nnext";
  assert.equal((await of({ type: "text", text })).textContent, text, "the text stays whole");
});

test("a video without a thumbnail opens in a player", async () => {
  const box = await of({ type: "video", text: "" });
  box.querySelector("img").fire("error");
  const video = box.querySelector("video");
  assert.equal(video.getAttribute("src"), "/file?chat_id=10&ts=1&token=5".replace("chat_id", "chat"));
  video.fire("error");
  assert.equal(box.querySelector(".missing").textContent, "The file is not on this computer");
});

test("a photo without a thumbnail shows the file", async () => {
  const box = await of({ type: "photo", text: "" });
  box.querySelector("img").fire("error");
  assert.doesNotMatch(box.querySelector("img").getAttribute("src") + box.querySelector("img").src, /undefined/);
  box.querySelector("img").fire("error");
  assert.ok(box.querySelector(".missing"));
});

test("a size over a gigabyte", async () => {
  assert.match((await of({ type: "file", file_name: "a.iso", file_size: 6 * 1024 ** 3 })).textContent, /a\.iso \(6\.0 GB\)/);
});

test("a file or a photo that is not there says so when it is opened", async () => {
  for (const [m, opener] of [[{ type: "file", file_name: "a.pdf" }, ".file"], [{ type: "photo", text: "" }, ".photo-open"]]) {
    const tab = await openTab();
    const box = tab.document.createElement("div");
    box.append(...(await tab.module("body.js")).body({ chat_id: 10, ts: 1, token: "5", ...m }));
    box.querySelector(opener).fire("click");
    await settle();
    assert.deepEqual(tab.opened, ["/file?chat=10&ts=1&token=5"]);
    assert.equal(box.querySelector(".missing"), null);
    tab.server.missing = () => true;
    for (let i = 0; i < 2; i++) box.querySelector(opener).fire("click");
    await settle();
    assert.equal(tab.opened.length, 1);
    assert.equal(box.querySelectorAll(".missing").length, 1);
  }
});

test("a call shows its time as a clock does, a message without a text its type in words", async () => {
  assert.match((await of({ type: "call", call_outcome: "connected", duration: 3725 })).textContent, /duration 1:02:05/);
  assert.equal((await of({ type: "location", text: "" })).textContent, "Location");
  assert.equal((await of({ type: "type12", text: "" })).textContent, "A message viberdb does not know (type12)");
});
