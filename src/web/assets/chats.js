// The list of chats (spec 022 User Story 1): the records of `chats`, newest first, filtered by name or phone.
import { call, el, face, mainPane, showError } from "/assets/app.js";
import { fold, t, tn } from "/assets/i18n.js";
import { exportOf, openChat } from "/assets/messages.js";

let chats = [];
let current = null;
/// The export of several chats: the ids ticked in the list (null outside of it), and its pane.
let picked = null;
let pickPane = null;
/// The first view of the main pane, shown again when the choice ends and no chat was open.
const home = document.getElementById("home");

/// Loads every chat (page by page) and shows the list; with `go` opens the chat the address names (by default when
/// none is open). `quiet`: the history changed, the list shown stays until the new one is there.
export async function loadChats(go = current === null, quiet = false) {
  const list = document.getElementById("chat-list");
  const all = document.getElementById("chat-all").checked;
  if (!quiet) list.replaceChildren(el("p", { class: "empty" }, t("loading")));
  try {
    const out = [];
    let offset = 0;
    for (;;) {
      const d = await call("chats", { page: 1000, offset, all, preview: true });
      out.push(...d.records);
      if (!d.next || d.next.offset === undefined) break;
      offset = d.next.offset;
    }
    chats = out;
    render();
    if (go) openWanted();
  } catch (e) {
    // the next change loads it again
    if (quiet) return;
    list.replaceChildren();
    showError(list, "error", e);
  }
}

/// Opens the chat the address names (`#chat=ID`), unless it is open already; whether the address names one.
export function openWanted() {
  const wanted = /^#chat=(-?\d+)$/.exec(window.location.hash);
  if (!wanted) return false;
  if (wanted[1] === current) {
    document.body.classList.add("in-chat");
    return true;
  }
  const chat = chatById(wanted[1]);
  const all = document.getElementById("chat-all");
  if (chat) openChat(chat);
  else if (!all.checked) {
    // a chat without messages is only in the full list
    all.checked = true;
    loadChats(true);
  } else {
    setCurrent(null);
    document.body.classList.add("in-chat");
    mainPane().append(
      el("div", { class: "chat-head" }, el("button", { class: "back", onclick: () => document.body.classList.remove("in-chat") }, t("back"))),
      el("p", { class: "empty" }, t("no_chat")));
  }
  return true;
}

/// Opens the open chat, or the export of the chats ticked, anew (the language changed); whether there is one.
export function reopenChat() {
  if (picked) {
    pickPane = null;
    showPicked();
    return true;
  }
  const chat = current !== null && chatById(current);
  if (chat) openChat(chat);
  return Boolean(chat);
}

/// Shows the first view: "Back" from the first chat or search opened.
export function goHome() {
  setCurrent(null);
  document.body.classList.remove("in-chat");
  mainPane().append(home);
}

/// The chat record of an id.
export function chatById(id) {
  return chats.find((c) => String(c.id) === String(id));
}

/// A message came in a chat (live updates): the chat goes to the top with its new time; a chat the list does not
/// have yet makes the list load again.
export function bumpChat(m, fresh) {
  const c = chatById(m.chat_id);
  if (!c) {
    loadChats(undefined, true);
    return;
  }
  c.last = m.time || c.last;
  if (fresh) {
    c.preview = String(m.text || m.file_name || "").replace(/\s+/g, " ").slice(0, 80);
    c.preview_type = m.type;
  }
  if (fresh) c.messages = (Number(c.messages) || 0) + 1;
  chats = [c, ...chats.filter((x) => x !== c)];
  render();
}

/// Marks the chat that is open.
export function setCurrent(id) {
  current = id === null ? null : String(id);
  for (const b of document.querySelectorAll(".chat")) b.setAttribute("aria-current", b.dataset.id === current ? "true" : "false");
}

/// Whether the text `q` typed as a phone is a part of `phone`, or the whole number in its local form: the last
/// digits decide, the prefixes 80, 8 and 0 fall away (as `PhoneQuery` of viberdb compares).
function phoneFits(q, phone) {
  const digits = q.replace(/\D/g, "");
  const number = phone.replace(/\D/g, "");
  if (!/^[\d +().-]+$/.test(q) || digits.length < 3 || !number) return false;
  if (number.includes(digits)) return true;
  const tails = [digits, ...["80", "8", "0"].filter((p) => digits.startsWith(p)).map((p) => digits.slice(p.length))];
  return tails.some((d) => {
    const n = Math.min(9, d.length, number.length);
    return d.length >= 7 && n >= 7 && d.slice(-n) === number.slice(-n);
  });
}

function render() {
  const list = document.getElementById("chat-list");
  const q = fold(document.getElementById("chat-filter").value.trim());
  const shown = chats.filter((c) => !q || fold(c.name).includes(q) || String(c.phones || "").split(" ").some((p) => phoneFits(q, p)));
  // drawn anew while the owner reads it: the place and the focus stay
  const { scrollTop } = list;
  const focused = list.contains(document.activeElement) ? document.activeElement.dataset.id : null;
  list.replaceChildren(...shown.map(row));
  list.scrollTop = scrollTop;
  if (focused) list.querySelector(`.chat[data-id="${focused}"]`)?.focus({ preventScroll: true });
  setCurrent(current);
}

/// The type of a last message without text, in the language of the page; a code Viber's tables do not name
/// (`typeN`, seen on community posts Viber did not download) is just "message".
function previewType(type) {
  const key = "pt_" + type;
  const text = t(key);
  return text === key ? t("unknown_type") : text;
}

/// The pictures of the chats, made once: the list is drawn again on every key of the filter and every new message,
/// and a new img would load the picture again (the browser keeps it ten minutes, in the network mode not at all). The slot keeps the letter that
/// replaces a picture that failed.
const faces = new Map();

function faceOf(c) {
  const key = String(c.id);
  if (!faces.has(key)) faces.set(key, el("span", { class: "face-slot" }, face("chat", c.id, c.name)));
  return faces.get(key);
}

function row(c) {
  const key = String(c.id);
  const tick = picked && el("input", { type: "checkbox", class: "tick", tabindex: "-1", "aria-hidden": "true" });
  if (tick) tick.checked = picked.has(key);
  return el("button", {
    class: "chat", "data-id": c.id, "aria-pressed": picked ? String(picked.has(key)) : null,
    onclick: () => (picked ? toggle(key) : openChat(c)),
  },
    tick,
    faceOf(c),
    el("span", { class: "chat-body" },
      el("span", { class: "chat-name" }, c.name || "-"),
      el("span", { class: "chat-preview" }, c.preview || (c.preview_type ? "[" + previewType(c.preview_type) + "]" : "")),
      el("span", { class: "chat-meta" },
        el("span", {}, t("kind_" + c.kind) + ", " + tn(c.messages, "messages_n")),
        el("span", {}, (c.last || "").slice(0, 16)))));
}

/// Starts or ends the choice of chats to export together.
function pick() {
  const button = document.getElementById("chat-pick");
  const bar = document.getElementById("pick-bar");
  if (picked) {
    picked = null;
    pickPane = null;
    button.dataset.i18n = "pick_chats";
    button.textContent = t("pick_chats");
    bar.hidden = true;
    render();
    const open = current !== null && chatById(current);
    if (open) {
      openChat(open);
    } else {
      goHome();
    }
    return;
  }
  picked = new Set();
  button.dataset.i18n = "pick_cancel";
  button.textContent = t("pick_cancel");
  bar.hidden = false;
  render();
  showPicked();
}

/// Ticks a chat or takes its tick away.
function toggle(key) {
  if (picked.has(key)) picked.delete(key);
  else picked.add(key);
  render();
  showPicked();
}

/// The pane of the export of the chats ticked: their names and the form; made once, then brought up to date, so a
/// period typed stays.
function showPicked() {
  if (!pickPane || !pickPane.isConnected) {
    const title = el("h2", {});
    const names = el("ul", { class: "picked" });
    const form = exportOf([]);
    const main = mainPane();
    main.append(
      el("div", { class: "chat-head" },
        el("button", { class: "back", onclick: () => document.body.classList.remove("in-chat") }, t("back")),
        title),
      form,
      el("div", { class: "results" }, names));
    pickPane = { main, title, names, form };
  }
  const ids = [...picked];
  pickPane.title.textContent = t("export_chats", { n: ids.length });
  pickPane.form.setChats(ids);
  pickPane.names.replaceChildren(...(ids.length
    ? ids.map((id) => el("li", {}, (chatById(id) || {}).name || "-"))
    : [el("li", { class: "empty" }, t("pick_hint"))]));
  document.getElementById("picked-n").textContent = t("picked_n", { n: ids.length });
}

document.getElementById("chat-pick").addEventListener("click", pick);
document.getElementById("pick-next").addEventListener("click", () => {
  showPicked();
  document.body.classList.add("in-chat");
});
document.getElementById("chat-filter").addEventListener("input", () => {
  render();
  document.getElementById("chat-list").scrollTop = 0;
});
document.getElementById("chat-all").addEventListener("change", () => loadChats());
