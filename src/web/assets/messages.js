// The messages of a chat (spec 022 User Story 1): every field of the `messages` records, older ones loaded as
// the owner scrolls up, newer ones as they scroll down after a jump to a found message.
import { call, el, face, mainPane, showError } from "/assets/app.js";
import { t } from "/assets/i18n.js";
import { setCurrent } from "/assets/chats.js";
import { dateField } from "/assets/dates.js";
import { openChatPeople, openSender } from "/assets/people.js";

const PAGE = 100;
/// The view of the open chat.
let view = null;

/// The export of User Story 6 for the chats of `ids`: a plain form, so the browser downloads the archive as it comes
/// and can cancel it; `setChats` of the form changes the chats.
export function exportOf(ids) {
  const chats = el("span", { class: "export-chats" });
  const submit = el("button", { type: "submit" }, t("download"));
  const form = el("form", { class: "filters export", method: "post", action: "/api/export" },
    chats,
    el("label", {}, t("f_since"), " ", dateField("since")),
    el("label", {}, t("f_until"), " ", dateField("until")),
    el("label", {}, el("input", { type: "checkbox", name: "deleted" }), t("f_deleted")),
    submit,
    el("span", { class: "hint" }, t("export_hint")));
  form.setChats = (list) => {
    chats.replaceChildren(...list.map((id) => el("input", { type: "hidden", name: "chat", value: id })));
    submit.disabled = list.length === 0;
  };
  form.setChats(ids);
  return form;
}

/// The key of a message: its token, or its time without one.
function key(m) {
  return m.token && m.token !== "0" ? "t" + m.token : "c" + m.ts;
}

/// The token a reaction record is about ("reaction to message N", written by viberdb, not by a person).
function reactionTarget(m) {
  const r = /(\d+)\s*$/.exec(m.text || "");
  return r ? r[1] : null;
}

/// Opens a chat at its newest messages, or around the message `at` ({time, token}).
export async function openChat(chat, at = null) {
  setCurrent(chat.id);
  window.history.replaceState(null, "", "#chat=" + chat.id);
  document.body.classList.add("in-chat");
  const main = mainPane();
  const feed = el("div", { class: "feed", role: "log", tabindex: "0", "aria-label": chat.name || "" });
  const exportForm = exportOf([chat.id]);
  exportForm.hidden = true;
  main.append(
    el("div", { class: "chat-head" },
      el("button", { class: "back", onclick: () => document.body.classList.remove("in-chat") }, t("back")),
      el("button", { type: "button", class: "chat-title", title: t(chat.kind === "direct" ? "open_card" : "open_members"), onclick: () => openChatPeople(chat) },
        face("chat", chat.id, chat.name),
        el("h2", {}, chat.name || "-")),
      el("span", { class: "chat-meta" }, chat.members + " " + t("members_n")),
      el("button", { onclick: () => exportForm.toggleAttribute("hidden") }, t("export"))),
    exportForm,
    feed);
  // reactions: by the token of the message they are about, each once (a reaction comes with the page of its own
  // time, maybe before its message is loaded)
  view = { chat, feed, items: new Map(), order: [], reactions: new Map(), atStart: false, atEnd: at === null, busy: false };
  try {
    if (at) {
      const time = at.ts ? "@" + at.ts : at.time;
      await load({ chat: String(chat.id), until: time, last: PAGE / 2, reactions: true }, "end");
      await load({ chat: String(chat.id), since: time, page: PAGE, reactions: true }, "end");
      const hit = feed.querySelector('[data-key="t' + CSS.escape(String(at.token)) + '"]');
      if (hit) {
        hit.classList.add("hit");
        hit.scrollIntoView({ block: "center" });
      }
    } else {
      await load({ chat: String(chat.id), last: PAGE, reactions: true }, "end");
      feed.scrollTop = feed.scrollHeight;
    }
  } catch (e) {
    showError(feed, "error", e);
  }
  feed.addEventListener("scroll", onScroll);
}

function onScroll() {
  const v = view;
  if (!v || v.busy) return;
  if (v.feed.scrollTop < 200 && !v.atStart) older();
  else if (!v.atEnd && v.feed.scrollHeight - v.feed.scrollTop - v.feed.clientHeight < 200) newer();
}

async function older() {
  const v = view;
  const first = v.order.length ? v.items.get(v.order[0]).m : null;
  if (!first) return;
  const before = v.feed.scrollHeight;
  // by the exact time, the millisecond of the first message included (others of the same time are older than
  // it in the list too); the ones already shown are skipped
  const added = await load({ chat: String(v.chat.id), until: at(first, 1), last: PAGE, reactions: true }, "start");
  if (added === 0) v.atStart = true;
  v.feed.scrollTop += v.feed.scrollHeight - before;
}

async function newer() {
  const v = view;
  const last = v.order.length ? v.items.get(v.order[v.order.length - 1]).m : null;
  if (!last) return;
  const added = await load({ chat: String(v.chat.id), since: at(last, 0), page: PAGE, reactions: true }, "end");
  if (added === 0) v.atEnd = true;
}

/// The exact time of a message for `since`/`until` (`@` and its ms, plus `more`); its local time when a record
/// has no `ts`.
function at(m, more) {
  return m.ts ? "@" + (Number(m.ts) + more) : m.time;
}

/// The node of a message with the reactions to it known so far.
function node(m) {
  const n = message(m);
  showReactions(n, m.token);
  return n;
}

/// Loads a page and puts the new messages at the start or the end; the number of new ones.
async function load(args, where) {
  const v = view;
  v.busy = true;
  try {
    const d = await call("messages", args);
    const fresh = [];
    const reactions = [];
    for (const m of d.records) {
      if (m.type === "reaction") reactions.push(m);
      else if (!v.items.has(key(m))) fresh.push(m);
    }
    const nodes = fresh.map((m) => {
      const n = node(m);
      v.items.set(key(m), { m, node: n });
      return n;
    });
    if (where === "start") {
      v.order.unshift(...fresh.map(key));
      v.feed.prepend(...nodes);
    } else {
      v.order.push(...fresh.map(key));
      v.feed.append(...nodes);
    }
    for (const r of reactions) addReaction(r);
    if (v.order.length) v.feed.querySelector(":scope > p.empty")?.remove();
    else if (!v.feed.querySelector(":scope > p.empty")) v.feed.append(el("p", { class: "empty" }, t("no_messages")));
    days();
    return fresh.length;
  } finally {
    v.busy = false;
  }
}

/// A deletion Viber recorded (an event of `events`): the message keeps its content and gets the mark.
export function markDeleted(d) {
  const v = view;
  if (!v || String(d.chat_id) !== String(v.chat.id)) return;
  const item = v.items.get("t" + d.token);
  if (!item) return;
  const m = { ...item.m, deleted_in_viber: d.time, deleted_for: d.deleted_for };
  const n = node(m);
  item.node.replaceWith(n);
  v.items.set("t" + d.token, { m, node: n });
}

/// Loads what came after the newest message of the open chat (a backup copy changed).
export async function refreshNewer() {
  const v = view;
  if (!v || !v.atEnd || v.busy) return;
  const last = v.order.length ? v.items.get(v.order[v.order.length - 1]).m : null;
  const args = last ? { since: at(last, 0) } : { last: PAGE };
  const near = v.feed.scrollHeight - v.feed.scrollTop - v.feed.clientHeight < 80;
  await load({ chat: String(v.chat.id), page: PAGE, reactions: true, ...args }, "end");
  if (near) v.feed.scrollTop = v.feed.scrollHeight;
}

/// Adds a message that came while the chat is open (live updates).
export function appendLive(m) {
  const v = view;
  if (!v || String(m.chat_id) !== String(v.chat.id)) return false;
  if (m.type === "reaction") {
    addReaction(m);
    return true;
  }
  const k = key(m);
  if (v.items.has(k)) {
    const old = v.items.get(k);
    const n = node(m);
    old.node.replaceWith(n);
    v.items.set(k, { m, node: n });
    return true;
  }
  const near = v.feed.scrollHeight - v.feed.scrollTop - v.feed.clientHeight < 80;
  const n = node(m);
  v.items.set(k, { m, node: n });
  v.order.push(k);
  v.feed.append(n);
  days();
  if (near) v.feed.scrollTop = v.feed.scrollHeight;
  else if (!v.feed.querySelector(".notice")) {
    v.feed.append(el("button", { class: "notice", onclick: (e) => {
      e.target.remove();
      v.feed.scrollTop = v.feed.scrollHeight;
    } }, t("jump_down")));
  }
  return true;
}

/// Keeps a reaction (once: a page asked again brings it again) and shows it under its message when that is
/// loaded, now or later.
function addReaction(r) {
  const target = reactionTarget(r);
  if (!target) return;
  const known = view.reactions.get(target) || new Map();
  if (known.has(key(r))) return;
  known.set(key(r), r);
  view.reactions.set(target, known);
  const item = view.items.get("t" + target);
  if (item) showReactions(item.node, target);
}

/// The line of who reacted under the node of a message, made anew from the reactions known.
function showReactions(n, token) {
  n.querySelector(".reactions")?.remove();
  const known = token && view.reactions.get(String(token));
  if (!known || !known.size) return;
  // who reacted opens their card, as the author of a message does
  const box = el("div", { class: "reactions" }, t("reaction_by"));
  for (const r of known.values()) {
    const who = r.outgoing ? t("me") : r.sender;
    box.append(" ", el("button", { type: "button", class: "reactor", title: t("open_card"), onclick: () => openSender(view.chat, r) }, who));
  }
  n.append(box);
}

/// The date lines between days.
function days() {
  const v = view;
  for (const d of v.feed.querySelectorAll(".day")) d.remove();
  let last = "";
  for (const k of v.order) {
    const { m, node } = v.items.get(k);
    const day = (m.time || "").slice(0, 10);
    if (day !== last) {
      node.before(el("div", { class: "day" }, day));
      last = day;
    }
  }
}

/// The address of the file (or thumbnail) of a message.
function fileUrl(m, thumb) {
  const q = new URLSearchParams({ chat: m.chat_id, ts: m.ts, token: m.token || "" });
  if (thumb) q.set("thumb", "1");
  return "/file?" + q;
}

/// A text with its web addresses as links that open on a click, in a new tab, without a referrer.
function linked(text) {
  const out = [];
  const re = /https?:\/\/[^\s<>"']+/g;
  let at = 0;
  for (const r of String(text).matchAll(re)) {
    out.push(text.slice(at, r.index));
    out.push(el("a", { href: r[0], target: "_blank", rel: "noopener noreferrer" }, r[0]));
    at = r.index + r[0].length;
  }
  out.push(text.slice(at));
  return out;
}

function sizeText(n) {
  const b = Number(n);
  if (!b) return "";
  if (b < 1024) return b + " B";
  if (b < 1048576) return (b / 1024).toFixed(1) + " KB";
  return (b / 1048576).toFixed(1) + " MB";
}

/// The picture of a photo, video or gif: its thumbnail, the file when there is none, "missing" at the end.
function picture(m) {
  const img = el("img", { class: "thumb", alt: m.file_name || "", loading: "lazy", src: fileUrl(m, true) });
  let triedFile = false;
  img.addEventListener("error", () => {
    if (!triedFile) {
      triedFile = true;
      img.src = fileUrl(m, false);
    } else img.replaceWith(el("div", { class: "missing" }, t("file_missing")));
  });
  img.addEventListener("click", () => window.open(fileUrl(m, false), "_blank", "noopener,noreferrer"));
  return img;
}

function fileLink(m) {
  const name = m.file_name || t("open_file");
  return el("a", { class: "file", href: fileUrl(m, false), target: "_blank", rel: "noopener noreferrer" },
    name + (m.file_size ? " (" + sizeText(m.file_size) + ")" : ""));
}

/// The body of a message by its type.
function body(m) {
  const parts = [];
  switch (m.type) {
    case "photo": case "video": case "gif": case "image":
      parts.push(picture(m));
      break;
    case "voice": case "audio": {
      const audio = el("audio", { controls: true, preload: "metadata", src: fileUrl(m, false) });
      audio.addEventListener("error", () => audio.replaceWith(el("div", { class: "missing" }, t("file_missing"))));
      parts.push(audio);
      break;
    }
    case "file":
      parts.push(fileLink(m));
      break;
    case "sticker":
      parts.push(el("div", { class: "text" }, t("sticker") + (m.text ? " " + m.text : "")));
      return parts;
    case "call":
      parts.push(el("div", { class: "text" }, [t("call"), m.outgoing ? t("call_out") : t("call_in"),
        m.call_outcome ? t("outcome_" + m.call_outcome) : "",
        m.duration ? t("duration") + " " + m.duration : ""].filter(Boolean).join(", ")));
      return parts;
    case "deleted":
      parts.push(el("div", { class: "missing" }, t("deleted_message")));
      return parts;
    default:
  }
  if (m.text) parts.push(el("div", { class: "text" }, linked(m.text)));
  else if (m.type === "type0") parts.push(el("div", { class: "missing" }, t("pt_type0")));
  else if (!parts.length) parts.push(el("div", { class: "missing" }, t(m.type === "service" ? "service" : "unknown_type") + " (" + m.type + ")"));
  return parts;
}

/// One message.
function message(m) {
  if (m.type === "service" || m.type === "pin") {
    const what = m.type === "pin" ? t("pin") : m.text || t("service");
    return el("div", { class: "msg service", "data-key": key(m) }, (m.outgoing ? t("me") : m.sender) + ": " + what);
  }
  const group = view && view.chat.kind !== "direct";
  const meta = [m.time ? m.time.slice(11, 16) : "", m.edited ? t("edited") : "", m.forwarded ? t("forwarded") : ""];
  return el("div", { class: "msg" + (m.outgoing ? " out" : ""), "data-key": key(m) },
    group && !m.outgoing ? el("button", { type: "button", class: "who", onclick: () => openSender(view.chat, m) }, m.sender) : null,
    m.reply_text ? el("div", { class: "quote" }, m.reply_text) : null,
    body(m),
    m.deleted_in_viber ? el("div", { class: "deleted" },
      t("deleted_in_viber") + " " + m.deleted_in_viber + (m.deleted_for ? ", " + t("deleted_for") + " " + m.deleted_for : "")) : null,
    el("div", { class: "meta", title: m.time || "" }, meta.filter(Boolean).join(", ")));
}
