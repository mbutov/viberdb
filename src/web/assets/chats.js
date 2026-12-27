// The list of chats (spec 022 User Story 1): the records of `chats`, newest first, filtered by name or phone.
import { call, el, face, showError } from "/assets/app.js";
import { t } from "/assets/i18n.js";
import { openChat } from "/assets/messages.js";

let chats = [];
let current = null;

/// Loads every chat (page by page) and shows the list.
export async function loadChats() {
  const list = document.getElementById("chat-list");
  const all = document.getElementById("chat-all").checked;
  list.replaceChildren(el("p", { class: "empty" }, t("loading")));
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
    const wanted = /^#chat=(-?\d+)$/.exec(window.location.hash);
    if (wanted && current === null && chatById(wanted[1])) openChat(chatById(wanted[1]));
  } catch (e) {
    list.replaceChildren();
    showError(list, "error", e);
  }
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
    loadChats();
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

function render() {
  const list = document.getElementById("chat-list");
  const q = document.getElementById("chat-filter").value.trim().toLowerCase();
  const digits = q.replace(/\D/g, "");
  const shown = chats.filter((c) => !q || String(c.name).toLowerCase().includes(q)
    || (digits.length >= 3 && String(c.phones || "").replace(/\D/g, "").includes(digits)));
  list.replaceChildren(...shown.map(row));
  setCurrent(current);
}

function row(c) {
  return el("button", { class: "chat", "data-id": c.id, onclick: () => openChat(c) },
    face("chat", c.id, c.name),
    el("span", { class: "chat-body" },
      el("span", { class: "chat-name" }, c.name || "-"),
      el("span", { class: "chat-preview" }, c.preview || (c.preview_type ? "[" + c.preview_type + "]" : "")),
      el("span", { class: "chat-meta" },
        el("span", {}, t("kind_" + c.kind) + ", " + c.messages + " " + t("messages_n")),
        el("span", {}, (c.last || "").slice(0, 16)))));
}

document.getElementById("chat-filter").addEventListener("input", render);
document.getElementById("chat-all").addEventListener("change", loadChats);
