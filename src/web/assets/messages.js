// The messages of a chat (spec 022 User Story 1): every field of the `messages` records, older ones loaded as
// the owner scrolls up, newer ones as they scroll down after a jump to a found message.
import { call, el, face, goTo, mainPane, showError } from "/assets/app.js";
import { body } from "/assets/body.js";
import { t, tn } from "/assets/i18n.js";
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
  goTo("#chat=" + chat.id);
  document.body.classList.add("in-chat");
  const main = mainPane();
  view?.sizes.disconnect();
  const feed = el("div", { class: "feed", role: "log", tabindex: "0", "aria-label": chat.name || "" });
  const exportForm = exportOf([chat.id]);
  exportForm.hidden = true;
  main.append(
    el("div", { class: "chat-head" },
      el("button", { class: "back", onclick: () => document.body.classList.remove("in-chat") }, t("back")),
      el("button", { type: "button", class: "chat-title", title: t(chat.kind === "direct" ? "open_card" : "open_members"), onclick: () => openChatPeople(chat) },
        face("chat", chat.id, chat.name),
        el("h2", {}, chat.name || "-")),
      el("span", { class: "chat-meta" }, chat.members === "" ? "" : tn(chat.members, "members_n")),
      el("button", { onclick: () => exportForm.toggleAttribute("hidden") }, t("export"))),
    exportForm,
    feed);
  // reactions: by the token of the message they are about, each once (a reaction comes with the page of its own
  // time, maybe before its message is loaded)
  const v = { chat, feed, items: new Map(), order: [], reactions: new Map(), atStart: false, atEnd: false, busy: false, late: false, stale: false,
    end: false, place: null, hold: null };
  // a picture that loads, a window that changes: what the owner reads stays where it was
  v.sizes = new ResizeObserver(() => settle(v));
  v.sizes.observe(feed);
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
        v.hold = "t" + at.token;
        remember(v);
      }
    } else {
      v.atStart = !await loadEnd(v, {});
      v.atEnd = true;
      toEnd(v);
    }
  } catch (e) {
    v.atEnd = at === null;
    showError(feed, "error", e);
  }
  feed.addEventListener("scroll", onScroll);
  for (const own of ["wheel", "touchmove", "pointerdown", "keydown"]) feed.addEventListener(own, () => { v.hold = null; }, { passive: true });
}

/// Keeps in mind what the owner looks at: the end of the chat, or the first message in sight and its place. The
/// message found by a search stays the one until the owner scrolls (`hold`): the pictures after it load later.
function remember(v) {
  const f = v.feed;
  v.end = !v.hold && v.atEnd && f.scrollHeight - f.scrollTop - f.clientHeight < 80;
  const top = f.getBoundingClientRect().top;
  const place = (k) => v.items.get(k).node.getBoundingClientRect();
  let from = 0;
  for (let to = v.order.length; from < to;) {
    const middle = (from + to) >> 1;
    if (place(v.order[middle]).bottom > top) to = middle;
    else from = middle + 1;
  }
  const seen = v.hold && v.items.has(v.hold) ? v.hold : v.order[from];
  v.place = seen === undefined ? null : { key: seen, top: place(seen).top - top };
}

/// Puts the feed back to what `remember` kept, after something above it or in it changed its height (the browser
/// does not do it: `overflow-anchor` in app.css, Safari has none).
function settle(v) {
  const f = v.feed;
  const item = v.place && v.items.get(v.place.key);
  if (v.end) f.scrollTop = f.scrollHeight;
  else if (item) {
    const by = item.node.getBoundingClientRect().top - f.getBoundingClientRect().top - v.place.top;
    if (Math.abs(by) >= 1) f.scrollTop += by;
  }
}

/// Scrolls to the newest message and stays there.
function toEnd(v) {
  v.feed.querySelector(".notice")?.remove();
  v.hold = null;
  v.end = true;
  settle(v);
}

/// The button that says there are new messages below, always the last in the feed.
function notice(v) {
  v.feed.append(v.feed.querySelector(".notice") || el("button", { class: "notice", onclick: () => toEnd(v) }, t("jump_down")));
}

function onScroll() {
  const v = view;
  if (!v) return;
  remember(v);
  if (v.end) v.feed.querySelector(".notice")?.remove();
  if (v.busy) return;
  if (v.feed.scrollTop < 200 && !v.atStart) older();
  else if (!v.atEnd && v.feed.scrollHeight - v.feed.scrollTop - v.feed.clientHeight < 200) newer();
}

async function older() {
  const v = view;
  const first = v.order.length ? v.items.get(v.order[0]).m : null;
  if (!first) return;
  // by the exact time, the millisecond of the first message included (others of the same time are older than
  // it in the list too); the ones already shown are skipped
  v.atStart = !await load(v, { until: at(first, 1) }, "start");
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
  v.sizes.observe(n);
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
    remember(v);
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
    if (v.feed.querySelector(".notice")) notice(v);
    settle(v);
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
  const old = v.items.get(k).node;
  v.sizes.unobserve(old);
  old.replaceWith(n);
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
  const more = await load(v, last ? { since: at(last, 0) } : {}, "end");
  const came = last && v.order[v.order.length - 1] !== key(last);
  // more than a page came: the rest is loaded on the way down
  if (last) v.atEnd = !more;
  else v.atStart = !more;
  if (came && !v.end) notice(v);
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
  remember(v);
  for (const k of refreshReactions(v, now, since.ts, v.atEnd ? Infinity : last.ts)) showUnder(v, k);
  for (const k of asked) {
    const m = now.get(k);
    if (!m) {
      const { node: gone } = v.items.get(k);
      v.sizes.unobserve(gone);
      gone.remove();
      v.items.delete(k);
    } else if (JSON.stringify(m) !== JSON.stringify(v.items.get(k).m)) replace(v, k, m);
  }
  v.order = v.order.filter((k) => v.items.has(k));
  emptyLine(v);
  days(v);
  settle(v);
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
  remember(v);
  const n = node(v, m);
  v.items.set(k, { m, node: n });
  v.order.push(k);
  v.feed.append(n);
  emptyLine(v);
  days(v);
  settle(v);
  if (!v.end) notice(v);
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
      t("deleted_in_viber") + " " + m.deleted_in_viber + (m.deleted_for ? ", " + t("deleted_for_" + m.deleted_for) : "")) : null,
    el("div", { class: "meta", title: m.time || "" }, meta.filter(Boolean).join(", ")));
}
