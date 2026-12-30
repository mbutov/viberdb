// The search over every chat (spec 022 User Story 2): the `search` tool with its filters, built from its input
// schema, results with the matched words marked, a click opens the chat at the message.
import { call, el, goTo, mainPane, renameView, showError } from "/assets/app.js";
import { t } from "/assets/i18n.js";
import { chatById, setCurrent } from "/assets/chats.js";
import { openChat } from "/assets/messages.js";
import { dateField, dayAfter } from "/assets/dates.js";
import { marked } from "/assets/marks.js";

/// The filters shown, in this order (the parameters of the `search` tool).
const FILTERS = ["chat", "kind", "from", "type", "since", "until", "deleted", "word", "forms", "fuzzy", "regex", "meta", "limit"];
let schema = null;

async function searchSchema() {
  if (!schema) {
    const r = await fetch("/api/tools");
    const d = await r.json();
    schema = (d.tools.find((x) => x.name === "search") || {}).inputSchema || { properties: {} };
  }
  return schema;
}

/// The form of the filters, from the schema of the tool, filled with `values`.
function filters(props, values) {
  const box = el("form", { class: "filters search-filters", onsubmit: (e) => e.preventDefault() });
  for (const name of FILTERS) {
    const p = props[name];
    if (!p) continue;
    const label = t("f_" + name);
    let input;
    if (p.type === "boolean") {
      input = el("input", { type: "checkbox", name });
      input.checked = Boolean(values[name]);
      box.append(el("label", { title: p.description || "" }, input, label));
      continue;
    }
    if (p.enum) {
      input = el("select", { name }, el("option", { value: "" }, t("any")), ...p.enum.map((v) => el("option", { value: v }, t("kind_" + v))));
    } else if (name === "since" || name === "until") {
      input = dateField(name, values[name]);
    } else if (p.type === "integer") {
      input = el("input", { type: "number", name, min: "1", class: "num" });
    } else {
      input = el("input", { type: "text", name, placeholder: p.type === "array" ? "photo,file" : "" });
    }
    if (name !== "since" && name !== "until") input.value = values[name] || "";
    // the description of `until` says that its time is not included; the day chosen here is (`dayAfter`)
    box.append(el("label", { title: name === "until" ? "" : p.description || "" }, label, " ", input));
  }
  return box;
}

/// The filters set in the form, by name ("1" for a tick).
function valuesOf(form) {
  const out = {};
  for (const e of form.elements) {
    const v = e.type === "checkbox" ? (e.checked ? "1" : "") : e.value.trim();
    if (e.name && v) out[e.name] = v;
  }
  return out;
}

/// The address of a search with its filters (`parseSearch` reads it).
function address(text, values) {
  return "#search=" + encodeURIComponent(text) + Object.entries(values).map(([k, v]) => "&" + k + "=" + encodeURIComponent(v)).join("");
}

/// The search an address names: {text, values}, or null.
export function parseSearch(hash) {
  const wanted = /^#search=([^&]*)(.*)$/.exec(hash);
  if (!wanted) return null;
  let text = wanted[1];
  try {
    text = decodeURIComponent(text);
  } catch {
    // typed by hand, with a "%" of its own
  }
  return { text, values: Object.fromEntries(new URLSearchParams(wanted[2])) };
}

/// The arguments of the tool from the field and the filters.
function args(text, form) {
  const a = {};
  if (text.trim()) a.text = text.trim();
  for (const e of form.elements) {
    if (!e.name) continue;
    if (e.type === "checkbox") {
      if (e.checked) a[e.name] = true;
    } else if (e.value.trim()) {
      const v = e.value.trim();
      a[e.name] = e.name === "until" ? dayAfter(v) : e.name === "type" ? v.split(",").map((s) => s.trim()).filter(Boolean) : e.type === "number" ? Number(v) : v;
    }
  }
  return a;
}

/// Shows the search pane and runs the query with the filters of `values`; by default those of the search on the
/// screen, so a new text keeps them.
export async function startSearch(text, values = null) {
  const before = document.querySelector(".search-filters");
  values = values || (before ? valuesOf(before) : {});
  setCurrent(null);
  goTo(address(text, values));
  document.body.classList.add("in-chat");
  const main = mainPane();
  const waiting = el("p", { class: "empty" }, t("loading"));
  main.append(waiting);
  let props;
  try {
    props = (await searchSchema()).properties || {};
  } catch (e) {
    waiting.replaceChildren();
    showError(waiting, "search_error", e);
    return;
  }
  // another search or a chat opened meanwhile
  if (!waiting.isConnected) return;
  waiting.remove();
  const form = filters(props, values);
  const results = el("div", { class: "results", role: "region", "aria-live": "polite" });
  const run = () => {
    // "Back" from a message found returns to the search as it was
    renameView(address(text, valuesOf(form)));
    query(text, form, results, 0, true);
  };
  form.addEventListener("change", run);
  main.append(el("div", { class: "chat-head" },
    el("button", { class: "back", onclick: () => document.body.classList.remove("in-chat") }, t("back")),
    el("h2", {}, text)), form, results);
  run();
}

/// Counts the queries, so an answer that comes late does not replace a newer one.
let asked = 0;

async function query(text, form, results, offset, fresh) {
  if (!form.checkValidity()) {
    form.reportValidity();
    return;
  }
  const mine = ++asked;
  const a = args(text, form);
  if (fresh) results.replaceChildren(el("p", { class: "empty" }, t("loading")));
  if (!Object.keys(a).length) {
    results.replaceChildren();
    return;
  }
  try {
    const d = await call("search", { ...a, offset, page: 100 });
    if (mine !== asked) return;
    if (fresh) results.replaceChildren();
    results.querySelector(".more")?.remove();
    if (fresh && !d.records.length) results.append(el("p", { class: "empty" }, t("no_results")));
    for (const m of d.records) results.append(result(m, text, a));
    if (d.next && d.next.offset !== undefined) {
      results.append(el("button", { class: "more", onclick: () => query(text, form, results, d.next.offset, false) }, t("more_results")));
    } else if (d.cut) results.append(el("p", { class: "empty" }, t("results_cut", d.cut)));
  } catch (e) {
    if (mine !== asked) return;
    results.replaceChildren();
    showError(results, "search_error", e);
    // what the program says is in English: what to look at, in the language of the page
    for (const [hint, about] of [["check_regex", a.regex], ["check_names", a.chat || a.from], ["check_types", a.type]]) {
      if (about) results.append(el("p", { class: "empty" }, t(hint)));
    }
  }
}

function result(m, text, how) {
  const shown = m.text || m.file_name || m.type;
  return el("button", {
    class: "result",
    onclick: () => openChat(chatById(m.chat_id) || { id: m.chat_id, name: m.chat, kind: "", members: "" }, { time: m.time, ts: m.ts, token: m.token }),
  },
  el("div", { class: "meta" }, m.chat + " - " + (m.outgoing ? t("me") : m.sender) + " - " + m.time),
  el("div", { class: "text" }, marked(String(shown), text, how)));
}
