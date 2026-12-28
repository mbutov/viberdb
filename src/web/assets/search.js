// The search over every chat (spec 022 User Story 2): the `search` tool with its filters, built from its input
// schema, results with the matched words marked, a click opens the chat at the message.
import { call, el, mainPane, showError } from "/assets/app.js";
import { t } from "/assets/i18n.js";
import { chatById, setCurrent } from "/assets/chats.js";
import { openChat } from "/assets/messages.js";
import { dateField } from "/assets/dates.js";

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

/// The form of the filters, from the schema of the tool.
function filters(props) {
  const box = el("form", { class: "filters", onsubmit: (e) => e.preventDefault() });
  for (const name of FILTERS) {
    const p = props[name];
    if (!p) continue;
    const label = t("f_" + name);
    let input;
    if (p.type === "boolean") {
      input = el("input", { type: "checkbox", name });
      box.append(el("label", { title: p.description || "" }, input, label));
      continue;
    }
    if (p.enum) {
      input = el("select", { name }, el("option", { value: "" }, t("any")), ...p.enum.map((v) => el("option", { value: v }, t("kind_" + v))));
    } else if (name === "since" || name === "until") {
      input = dateField(name);
    } else if (p.type === "integer") {
      input = el("input", { type: "number", name, min: "1", class: "num" });
    } else {
      input = el("input", { type: "text", name, placeholder: p.type === "array" ? "photo,file" : "" });
    }
    box.append(el("label", { title: p.description || "" }, label, " ", input));
  }
  return box;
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
      a[e.name] = e.name === "type" ? v.split(",").map((s) => s.trim()).filter(Boolean) : e.type === "number" ? Number(v) : v;
    }
  }
  return a;
}

/// A text with the words of the query marked.
function marked(text, query, regex) {
  const words = regex ? [] : query.toLowerCase().split(/\s+/).filter((w) => w.length > 1);
  if (!words.length) return [text];
  const out = [];
  const low = text.toLowerCase();
  let at = 0;
  for (;;) {
    let best = -1;
    let len = 0;
    for (const w of words) {
      const i = low.indexOf(w, at);
      if (i >= 0 && (best < 0 || i < best)) {
        best = i;
        len = w.length;
      }
    }
    if (best < 0) break;
    out.push(text.slice(at, best), el("mark", {}, text.slice(best, best + len)));
    at = best + len;
  }
  out.push(text.slice(at));
  return out;
}

/// Shows the search pane and runs the query.
export async function startSearch(text) {
  setCurrent(null);
  window.history.replaceState(null, "", "#search=" + encodeURIComponent(text));
  document.body.classList.add("in-chat");
  const main = mainPane();
  const props = (await searchSchema()).properties || {};
  const form = filters(props);
  const results = el("div", { class: "results", role: "region", "aria-live": "polite" });
  const run = () => query(text, form, results, 0, true);
  form.addEventListener("change", run);
  main.append(el("div", { class: "chat-head" },
    el("button", { class: "back", onclick: () => document.body.classList.remove("in-chat") }, t("back")),
    el("h2", {}, text)), form, results);
  run();
}

async function query(text, form, results, offset, fresh) {
  if (!form.checkValidity()) {
    form.reportValidity();
    return;
  }
  const a = args(text, form);
  if (fresh) results.replaceChildren(el("p", { class: "empty" }, t("loading")));
  if (!Object.keys(a).length) {
    results.replaceChildren();
    return;
  }
  try {
    const d = await call("search", { ...a, offset, page: 100 });
    if (fresh) results.replaceChildren();
    results.querySelector(".more")?.remove();
    if (fresh && !d.records.length) results.append(el("p", { class: "empty" }, t("no_results")));
    for (const m of d.records) results.append(result(m, text, a.regex));
    if (d.next && d.next.offset !== undefined) {
      results.append(el("button", { class: "more", onclick: () => query(text, form, results, d.next.offset, false) }, t("more_results")));
    }
  } catch (e) {
    results.replaceChildren();
    showError(results, "search_error", e);
  }
}

function result(m, text, regex) {
  const shown = m.text || m.file_name || m.type;
  return el("button", {
    class: "result",
    onclick: () => openChat(chatById(m.chat_id) || { id: m.chat_id, name: m.chat, kind: "", members: "" }, { time: m.time, ts: m.ts, token: m.token }),
  },
  el("div", { class: "meta" }, m.chat + " - " + (m.outgoing ? t("me") : m.sender) + " - " + m.time),
  el("div", { class: "text" }, marked(String(shown), text, regex)));
}
