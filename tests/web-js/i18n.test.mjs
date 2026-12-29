// The texts of the pages (src/web/assets/i18n.js) in both languages.
import assert from "node:assert/strict";
import { test } from "node:test";
import { openTab } from "./page.mjs";

const KEYS = ["data-i18n", "data-i18n-placeholder", "data-i18n-label"];

test("both languages have the same keys with the same values to fill in", async () => {
  const { TEXTS } = await (await openTab({ also: { "i18n.js": "TEXTS" } })).module("i18n.js");
  assert.deepEqual(Object.keys(TEXTS), ["en", "ru"]);
  assert.deepEqual(Object.keys(TEXTS.ru).sort(), Object.keys(TEXTS.en).sort());
  const names = (text) => [...text.matchAll(/\{(\w+)\}/g)].map((r) => r[1]).sort();
  for (const [key, text] of Object.entries(TEXTS.en)) {
    assert.ok(text && TEXTS.ru[key], key + " is empty");
    assert.deepEqual(names(TEXTS.ru[key]), names(text), key);
  }
});

test("for whom a message was deleted has a text of its own in both languages", async () => {
  const { TEXTS } = await (await openTab({ also: { "i18n.js": "TEXTS" } })).module("i18n.js");
  // the values of `deleted_for`
  for (const who of ["me", "everyone"]) {
    for (const lang of ["en", "ru"]) assert.ok(TEXTS[lang]["deleted_for_" + who], lang + " " + who);
    assert.notEqual(TEXTS.ru["deleted_for_" + who], TEXTS.en["deleted_for_" + who]);
  }
});

test("every key index.html names has a text, shown in the language of the browser", async () => {
  for (const language of ["en", "ru"]) {
    const tab = await openTab({ language: language === "ru" ? "ru-RU" : "en-US", also: { "i18n.js": "TEXTS" } });
    const { TEXTS } = await tab.module("i18n.js");
    assert.equal(tab.document.documentElement.lang, language);
    for (const attribute of KEYS) {
      const named = tab.document.querySelectorAll(`[${attribute}]`);
      assert.ok(named.length > 0, attribute);
      for (const e of named) {
        const text = TEXTS[language][e.getAttribute(attribute)];
        assert.ok(text, `${language}: ${e.getAttribute(attribute)}`);
        const shown = { "data-i18n": e.textContent, "data-i18n-placeholder": e.placeholder, "data-i18n-label": e.getAttribute("aria-label") };
        assert.equal(shown[attribute], text);
      }
    }
  }
});

test("the language the owner chose is kept, an unknown key is shown as it is", async () => {
  const tab = await openTab({ language: "ru" });
  const { t, setLanguage, language } = await tab.module("i18n.js");
  assert.equal(t("picked_n", { n: 3 }), "Выбрано: 3");
  setLanguage("en", true);
  assert.equal(t("picked_n", { n: 3 }), "Chosen: 3");
  assert.match(tab.document.cookie, /^viberdb_lang=en;.*SameSite=Strict/);
  setLanguage("xx");
  assert.equal(language(), "en");
  assert.equal(t("no_such_key"), "no_such_key");
});
