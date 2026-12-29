// The messages of a chat (spec 022 User Story 1): every field of the `messages` records, older ones loaded as
// the owner scrolls up, newer ones as they scroll down after a jump to a found message.
import { call, el, face, mainPane, showError } from "/assets/app.js";
import { t } from "/assets/i18n.js";
import { setCurrent } from "/assets/chats.js";
import { dateField } from "/assets/dates.js";
import { followExport } from "/assets/export.js";
import { openChatPeople, openSender } from "/assets/people.js";

const PAGE = 100;
/// The largest page the server gives.
const MAX_PAGE = 1000;
/// The view of the open chat.
let view = null;

/// The export of User Story 6 for the chats of `ids`: a plain form, so the browser downloads the archive as it comes
/// and can cancel it; `setChats` of the form changes the chats. The page shows how far it is by the id posted.
export function exportOf(ids) {
  const chats = el("span", { class: "export-chats" });
  const submit = el("button", { type: "submit" }, t("download"));
  const id = el("input", { type: "hidden", name: "id" });
  const form = el("form", { class: "filters export", method: "post", action: "/api/export", onsubmit: () => { id.value = followExport(); } },
    chats, id,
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
  const v = { chat, feed, items: new Map(), order: [], reactions: new Map(), atStart: false, atEnd: false, busy: false, late: false, stale: false };
  view = v;
  try {
    if (at) {
      const time = at.ts ? "@" + at.ts : at.time;
      v.atStart = !await load(v, { until: time }, "end", PAGE / 2);
      v.atEnd = !await loadEnd(v, { since: time });
      const hit = feed.querySelector('[data-key="t' + CSS.escape(String(at.token)) + '"]');
      if (hit) {
        hit.classList.add("hit");
        hit.scrollIntoView({ block: "center" });
      }
    } else {
      v.atStart = !await loadEnd(v, {});
      v.atEnd = true;
      feed.scrollTop = feed.scrollHeight;
    }
  } catch (e) {
    v.atEnd = at === null;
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
  v.atStart = !await load(v, { until: at(first, 1) }, "start");
  v.feed.scrollTop += v.feed.scrollHeight - before;
  if (v.stale) await refreshShown();
}

async function newer() {
  const v = view;
  const last = v.order.length ? v.items.get(v.order[v.order.length - 1]).m : null;
  if (!last) return;
  v.atEnd = !await loadEnd(v, { since: at(last, 0) });
  if (v.stale) await refreshShown();
}

/// The exact time of a message for `since`/`until` (`@` and its ms, plus `more`); its local time when a record
/// has no `ts`.
function at(m, more) {
  return m.ts ? "@" + (Number(m.ts) + more) : m.time;
}

/// The node of a message with the reactions to it known so far.
function node(v, m) {
  const n = message(v, m);
  showReactions(v, n, m.token);
  return n;
}

/// A page of the records of the chat: the first `size` of a time (`since`), else the last ones. A full page without
/// a new message (only reactions, or many messages of one time) is asked again larger, then from where it ended, or
/// the paging would end there; the records of every page asked are given, in their order.
async function page(v, args, size) {
  const down = Boolean(args.since);
  let passed = [];
  for (;;) {
    const d = await call("messages", { chat: String(v.chat.id), reactions: true, page: size, ...(down ? {} : { last: size }), ...args });
    const full = d.records.length >= size;
    const some = d.records.some((m) => m.type !== "reaction" && !v.items.has(key(m)));
    if (full && !some && size < MAX_PAGE) {
      size = Math.min(size * 4, MAX_PAGE);
      continue;
    }
    const records = down ? [...passed, ...d.records] : [...d.records, ...passed];
    if (!full || some) return { records, more: full };
    const edge = down ? { since: at(d.records[d.records.length - 1], 0) } : { until: at(d.records[0], 1) };
    // a whole page of one time: there is no way past it
    if (edge.since === args.since && edge.until === args.until) return { records, more: false };
    passed = records;
    args = { ...args, ...edge };
  }
}

/// Loads a page into the view `v` (the owner may open another chat meanwhile) and puts the new messages at the
/// start or the end; whether there may be more.
async function load(v, args, where, size = PAGE) {
  v.busy = true;
  try {
    const d = await page(v, args, size);
    const fresh = [];
    const reactions = [];
    for (const m of d.records) {
      if (m.type === "reaction") reactions.push(m);
      else if (!v.items.has(key(m))) fresh.push(m);
    }
    const nodes = fresh.map((m) => {
      const n = node(v, m);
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
    for (const target of new Set(reactions.map((r) => keepReaction(v, r)))) showUnder(v, target);
    emptyLine(v);
    days(v);
    return d.more;
  } finally {
    v.busy = false;
  }
}

/// Loads a page at the end; once more when a message came meanwhile that this page may have missed (`late`, see
/// `appendLive`).
async function loadEnd(v, args) {
  let more;
  do {
    v.late = false;
    more = await load(v, args, "end");
  } while (v.late && !(args.since && more));
  return more;
}

/// The line that the chat has no messages: there only while it has none.
function emptyLine(v) {
  const line = v.feed.querySelector(":scope > p.empty");
  if (v.order.length) line?.remove();
  else if (!line) v.feed.append(el("p", { class: "empty" }, t("no_messages")));
}

/// Shows a message already loaded anew, as `m`.
function replace(v, k, m) {
  const n = node(v, m);
  v.items.get(k).node.replaceWith(n);
  v.items.set(k, { m, node: n });
}

/// A deletion Viber recorded (an event of `events`): the message keeps its content and gets the mark.
export function markDeleted(d) {
  const v = view;
  if (!v || String(d.chat_id) !== String(v.chat.id)) return;
  const item = v.items.get("t" + d.token);
  if (!item) return;
  replace(v, "t" + d.token, { ...item.m, deleted_in_viber: d.time, deleted_for: d.deleted_for });
}

/// Loads what came after the newest message of the open chat (a backup copy changed).
export async function refreshNewer() {
  const v = view;
  if (!v || !v.atEnd || v.busy) return;
  const last = v.order.length ? v.items.get(v.order[v.order.length - 1]).m : null;
  const near = v.feed.scrollHeight - v.feed.scrollTop - v.feed.clientHeight < 80;
  const more = await load(v, last ? { since: at(last, 0) } : {}, "end");
  // more than a page came: the rest is loaded on the way down
  if (last) v.atEnd = !more;
  else v.atStart = !more;
  if (near) v.feed.scrollTop = v.feed.scrollHeight;
}

/// Reads the messages shown again (a backup copy changed): an edit, a mark of a deletion or another reaction shows in
/// its place, a message or a reaction that left the copy goes. While a page is loading, after it.
export async function refreshShown() {
  const v = view;
  if (!v || !v.order.length) return;
  v.stale = v.busy;
  if (v.stale) return;
  const since = v.items.get(v.order[0]).m;
  const last = v.items.get(v.order[v.order.length - 1]).m;
  const asked = new Set(v.order);
  const args = { chat: String(v.chat.id), reactions: true, since: at(since, 0), ...(v.atEnd ? {} : { until: at(last, 1) }) };
  const now = new Map();
  v.busy = true;
  try {
    for (let offset = 0; offset !== undefined;) {
      const d = await call("messages", { ...args, page: MAX_PAGE, offset });
      for (const m of d.records) now.set(key(m), m);
      offset = d.next?.offset;
    }
  } finally {
    v.busy = false;
  }
  if (v !== view) return;
  const near = v.feed.scrollHeight - v.feed.scrollTop - v.feed.clientHeight < 80;
  for (const k of refreshReactions(v, now, since.ts, v.atEnd ? Infinity : last.ts)) showUnder(v, k);
  for (const k of asked) {
    const m = now.get(k);
    if (!m) {
      v.items.get(k).node.remove();
      v.items.delete(k);
    } else if (JSON.stringify(m) !== JSON.stringify(v.items.get(k).m)) replace(v, k, m);
  }
  v.order = v.order.filter((k) => v.items.has(k));
  emptyLine(v);
  days(v);
  if (near) v.feed.scrollTop = v.feed.scrollHeight;
}

/// Takes the reactions of the time `from`..`to` as they are in `now`; the tokens of the messages whose reactions
/// changed.
function refreshReactions(v, now, from, to) {
  const changed = new Set();
  for (const [target, known] of v.reactions) {
    for (const [k, r] of known) {
      if (r.ts < from || r.ts > to || now.has(k)) continue;
      known.delete(k);
      changed.add(target);
    }
  }
  for (const r of now.values()) if (r.type === "reaction") changed.add(keepReaction(v, r));
  return changed;
}

/// Adds a message that came while the chat is open (live updates).
export function appendLive(m) {
  const v = view;
  if (!v || String(m.chat_id) !== String(v.chat.id)) return false;
  if (m.type === "reaction") {
    showUnder(v, keepReaction(v, m));
    return true;
  }
  const k = key(m);
  if (v.items.has(k)) {
    replace(v, k, m);
    return true;
  }
  // an edit is an event of its own: the message it names gets the new text; one not loaded comes with it later
  if (m.edit_of) {
    const old = v.items.get("t" + m.edit_of);
    if (old) replace(v, "t" + m.edit_of, { ...old.m, text: m.text, edited: true });
    return true;
  }
  // the messages before it are not loaded yet: it comes after them on the way down
  if (!v.atEnd) {
    v.late = true;
    return true;
  }
  const near = v.feed.scrollHeight - v.feed.scrollTop - v.feed.clientHeight < 80;
  const n = node(v, m);
  v.items.set(k, { m, node: n });
  v.order.push(k);
  v.feed.append(n);
  emptyLine(v);
  days(v);
  if (near) v.feed.scrollTop = v.feed.scrollHeight;
  else if (!v.feed.querySelector(".notice")) {
    v.feed.append(el("button", { class: "notice", onclick: (e) => {
      e.target.remove();
      v.feed.scrollTop = v.feed.scrollHeight;
    } }, t("jump_down")));
  }
  return true;
}

/// Keeps a reaction (once: a page asked again brings it again); the token of its message, null when nothing changed.
function keepReaction(v, r) {
  const target = reactionTarget(r);
  if (!target) return null;
  const known = v.reactions.get(target) || new Map();
  if (known.has(key(r))) return null;
  known.set(key(r), r);
  v.reactions.set(target, known);
  return target;
}

/// Shows the reactions known under their message when that is loaded, now or later.
function showUnder(v, target) {
  const item = target && v.items.get("t" + target);
  if (item) showReactions(v, item.node, target);
}

/// The line of who reacted under the node of a message, made anew from the reactions known.
function showReactions(v, n, token) {
  n.querySelector(".reactions")?.remove();
  const known = token && v.reactions.get(String(token));
  if (!known || !known.size) return;
  // who reacted opens their card, as the author of a message does
  const box = el("div", { class: "reactions" }, t("reaction_by"));
  for (const r of known.values()) {
    const who = r.outgoing ? t("me") : r.sender;
    box.append(" ", el("button", { type: "button", class: "reactor", title: t("open_card"), onclick: () => openSender(v.chat, r) }, who));
  }
  n.append(box);
}

/// The date lines between days.
function days(v) {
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
function message(v, m) {
  if (m.type === "service" || m.type === "pin") {
    const what = m.type === "pin" ? t("pin") : m.text || t("service");
    return el("div", { class: "msg service", "data-key": key(m) }, (m.outgoing ? t("me") : m.sender) + ": " + what);
  }
  const group = v.chat.kind !== "direct";
  const meta = [m.time ? m.time.slice(11, 16) : "", m.edited ? t("edited") : "", m.forwarded ? t("forwarded") : ""];
  return el("div", { class: "msg" + (m.outgoing ? " out" : ""), "data-key": key(m) },
    group && !m.outgoing ? el("button", { type: "button", class: "who", onclick: () => openSender(v.chat, m) }, m.sender) : null,
    m.reply_text ? el("div", { class: "quote" }, m.reply_text) : null,
    body(m),
    m.deleted_in_viber ? el("div", { class: "deleted" },
      t("deleted_in_viber") + " " + m.deleted_in_viber + (m.deleted_for ? ", " + t("deleted_for") + " " + m.deleted_for : "")) : null,
    el("div", { class: "meta", title: m.time || "" }, meta.filter(Boolean).join(", ")));
}
