// The address book (spec 022 User Story 12): the records of `contacts`, found by a part of the name or the phone,
// each opening the card of the person, and what is shown as a file (`/contacts.vcf`, `/contacts.csv`).
import { call, el, face, mainPane, showError } from "/assets/app.js";
import { setCurrent } from "/assets/chats.js";
import { t } from "/assets/i18n.js";
import { openPerson } from "/assets/people.js";

/// How many people are added to the page at once, and the time without a key before the search runs.
const STEP = 200;
const PAUSE = 200;

/// The address of the file of the contacts: `id`, `grep`, `all`, `photos` of `web/contacts.rs`.
export function fileOf(ext, { id, grep, all, photos } = {}) {
  const q = Object.entries({ id, grep, all: all && 1, photos: photos && 1 }).filter(([, v]) => v)
    .map(([k, v]) => k + "=" + encodeURIComponent(v));
  return "/contacts." + ext + (q.length ? "?" + q.join("&") : "");
}

/// Everyone `contacts` finds by `grep`, page by page.
async function find(grep) {
  const out = [];
  for (let offset = 0; offset !== undefined;) {
    const d = await call("contacts", { page: 1000, offset, ...(grep && { grep }) });
    out.push(...d.records);
    offset = d.next?.offset;
  }
  return out;
}

/// Shows the address book in the main pane.
export function openContacts() {
  setCurrent(null);
  window.history.replaceState(null, "", "#contacts");
  document.body.classList.add("in-chat");
  const grep = el("input", { type: "search", autocomplete: "off", class: "contacts-find", placeholder: t("contacts_find"), "aria-label": t("contacts_find") });
  const all = el("input", { type: "checkbox" });
  const photos = el("input", { type: "checkbox" });
  const count = el("span", { role: "status" });
  const files = el("div", { class: "contacts-files" });
  const list = el("div", { class: "results" });
  const form = el("form", { class: "filters contacts-form" }, grep,
    el("label", {}, all, t("contacts_all")),
    files, el("label", {}, photos, t("contacts_photos")), count);
  // counts the searches, so an answer that comes late does not replace a newer one
  let asked = 0;
  let found = [];
  const link = (ext, text, n) => (n ? el("a", { href: fileOf(ext, { grep: grep.value.trim(), all: all.checked, photos: ext === "vcf" && photos.checked }), download: "" }, text)
    : el("span", { class: "off" }, text));
  const showFiles = () => {
    const phones = found.filter((c) => c.phone).length;
    files.replaceChildren(link("vcf", t("contacts_vcard"), phones), link("csv", t("contacts_csv"), found.length));
    count.textContent = t("contacts_n", { n: found.length })
      + (phones < found.length ? ", " + t("contacts_no_phone", { n: found.length - phones }) : "");
  };
  const more = () => {
    list.querySelector(".more")?.remove();
    const from = list.querySelectorAll(".person").length;
    list.append(...found.slice(from, from + STEP).map(person));
    if (found.length > from + STEP) list.append(el("button", { type: "button", class: "more", onclick: more }, t("more_results")));
  };
  const load = async () => {
    const mine = ++asked;
    try {
      const records = await find(grep.value.trim());
      if (mine !== asked) return;
      found = all.checked ? records : records.filter((c) => c.in_address_book);
      list.replaceChildren();
      showFiles();
      if (found.length) more();
      else list.append(el("p", { class: "empty" }, t("no_results")));
    } catch (e) {
      if (mine !== asked) return;
      found = [];
      showFiles();
      list.replaceChildren();
      showError(list, "error", e);
    }
  };
  let keys = 0;
  grep.addEventListener("input", () => {
    const key = ++keys;
    // the links would give what the list no longer shows
    files.replaceChildren();
    setTimeout(() => key === keys && load(), PAUSE);
  });
  form.addEventListener("submit", (e) => e.preventDefault());
  all.addEventListener("change", load);
  photos.addEventListener("change", showFiles);
  list.append(el("p", { class: "empty" }, t("loading")));
  mainPane().append(el("div", { class: "chat-head" },
    el("button", { class: "back", onclick: () => document.body.classList.remove("in-chat") }, t("back")),
    el("h2", {}, t("contacts"))), form, list);
  return load();
}

/// A contact of the list: the face, the name, the phone, the name in Viber when it is another one.
function person(c) {
  const name = c.name || c.client_name || c.phone || t("person") + " " + c.id;
  const meta = [c.phone, c.client_name !== name && c.client_name, c.birthday];
  return el("button", { type: "button", class: "person", onclick: () => openPerson(c.id, { name: c.name, phone: c.phone }) },
    face("contact", c.id, name),
    el("span", { class: "person-body" },
      el("span", { class: "person-name" }, name),
      el("span", { class: "person-meta" }, meta.filter(Boolean).join(", "))));
}

document.getElementById("contacts-open").addEventListener("click", openContacts);
