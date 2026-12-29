// The people of the history (spec 022 User Story 10): the card of a person - the photo and the avatars the
// backup copy kept, the names, the phone, the birthday, the messages, the calls and the chats with them - and
// the members of a group with their roles and its joins and leaves. Everything from the records of the
// commands (`contacts`, `stats`, `calls`, `chats`, `members`) and `/api/avatars`.
import { call, el, face, showError } from "/assets/app.js";
import { fileOf } from "/assets/contacts.js";
import { t, tn } from "/assets/i18n.js";

/// The dialog both views use, made once.
function dialog() {
  let d = document.getElementById("people");
  if (!d) {
    d = el("dialog", { id: "people", class: "people", "aria-labelledby": "people-title" });
    // a click on the backdrop closes it
    d.addEventListener("click", (e) => {
      if (e.target === d) d.close();
    });
    document.body.append(d);
  }
  return d;
}

/// The views the dialog came from (their nodes as they were and the scroll), for "Back"; empty when it opens.
const back = [];
/// Counts the views shown, so a card still loading does not replace a view shown after it.
let shown = 0;

/// Shows `parts` in the dialog under `title`, with "Back" when it came from another view.
function show(title, ...parts) {
  const d = dialog();
  if (!d.open) back.length = 0;
  shown++;
  d.replaceChildren(
    el("div", { class: "people-head" },
      back.length ? el("button", { type: "button", class: "people-back", onclick: goBack }, "\u2190 " + t("back")) : null,
      el("h2", { id: "people-title" }, title),
      el("button", { type: "button", class: "close", onclick: () => d.close() }, t("close"))),
    ...parts.filter(Boolean));
  if (!d.open) d.showModal();
  return d;
}

/// Opens another view from this one (`open` shows it), keeping this one as it is for "Back".
function forward(open) {
  const d = dialog();
  back.push({ nodes: [...d.childNodes], scroll: d.scrollTop });
  open();
}

/// Shows the view the dialog came from as it was left: its toggles, its list, its scroll.
function goBack() {
  const v = back.pop();
  if (!v) return;
  const d = dialog();
  shown++;
  d.replaceChildren(...v.nodes);
  d.scrollTop = v.scroll;
}

/// A row "label: value" (a text or an element) of a card; nothing for an empty value.
function row(label, value) {
  return value === "" || value === null || value === undefined ? null : el("div", { class: "kv" }, el("span", { class: "k" }, label), el("span", {}, value instanceof Node ? value : String(value)));
}

/// A phone as a link a program for calls opens: "tel:", "+" and the digits.
function phoneLink(phone) {
  const digits = String(phone || "").replace(/\D/g, "");
  return digits ? el("a", { href: "tel:+" + digits }, phone) : phone;
}

/// Seconds as H:MM:SS or M:SS.
function duration(s) {
  const n = Math.round(Number(s) || 0);
  const h = Math.floor(n / 3600);
  const m = Math.floor((n % 3600) / 60);
  const sec = String(n % 60).padStart(2, "0");
  return h ? h + ":" + String(m).padStart(2, "0") + ":" + sec : m + ":" + sec;
}

/// The first record of a tool, or null when it fails or gives none.
async function first(tool, args) {
  try {
    return (await call(tool, args)).records[0] || null;
  } catch {
    return null;
  }
}

/// The big photo of a card (a person or a group) with the earlier avatars the backup copy kept under it, newest first;
/// the big one is the last one kept, and says so, when Viber has none now. A click on the big one or on a kept one
/// shows it in its full size, with the others a step away.
async function photos(what, id, name) {
  const big = face(what, id, name);
  big.classList.add("big");
  // what the viewer steps through: the avatar now (while it shows), then the kept ones
  const all = [{ src: big.src, caption: t("avatar_now") }];
  const at = (src) => all.findIndex((x) => x.src === src);
  big.addEventListener("error", () => all.splice(0, 1), { once: true });
  const open = el("button", { type: "button", class: "big-photo", title: t("full_size"),
    onclick: () => { if (open.querySelector("img")) viewPhoto(all, at(big.src)); } }, big);
  const box = el("div", { class: "photos" }, open);
  try {
    const r = await fetch("/api/avatars/" + what + "/" + encodeURIComponent(id));
    const { avatars: kept = [], saved } = r.ok ? await r.json() : {};
    if (saved) {
      all[0].caption = t("avatar_saved", { date: saved });
      box.append(el("div", { class: "kept-title" }, t("avatar_saved", { date: String(saved).slice(0, 10) })));
    }
    if (kept.length) {
      const strip = el("div", { class: "kept" });
      for (const a of kept.slice().reverse()) {
        const src = new URL("/avatar/" + what + "/" + encodeURIComponent(id) + "?n=" + a.n, location.href).href;
        const label = t("avatar_of", { date: a.added });
        all.push({ src, caption: label });
        strip.append(el("button", { type: "button", class: "kept-one", title: t("full_size") + ": " + a.added,
          onclick: () => viewPhoto(all, at(src)) },
          el("img", { src, alt: label, loading: "lazy" }),
          el("span", {}, String(a.added || "").slice(0, 10))));
      }
      box.append(el("div", { class: "kept-title" }, t("kept_avatars", { n: kept.length })), strip);
    }
  } catch {
    // the photo alone
  }
  return box;
}

/// Shows avatar `i` of `list` ({src, caption}) in its own size (no more than the window), its size in pixels and
/// a link to the file; the arrows (buttons or keys) step to the newer and the older ones; Esc, a click on it or
/// the backdrop closes it. Its own dialog, over the card.
function viewPhoto(list, i) {
  if (i < 0 || i >= list.length) return;
  let d = document.getElementById("photo");
  if (!d) {
    d = el("dialog", { id: "photo", class: "photo" });
    d.addEventListener("click", (e) => {
      if (e.target === d || e.target.tagName === "IMG") d.close();
    });
    // on the document: a step replaces the focused button, and the focus leaves the dialog with it
    document.addEventListener("keydown", (e) => {
      if (!d.open) return;
      if (e.key === "ArrowLeft") d.step?.(-1);
      else if (e.key === "ArrowRight") d.step?.(1);
      else return;
      e.preventDefault();
    });
    document.body.append(d);
  }
  const { src, caption } = list[i];
  d.step = (by) => viewPhoto(list, i + by);
  const size = el("span", { class: "photo-size" });
  const img = el("img", { src, alt: caption });
  img.addEventListener("load", () => { size.textContent = t("photo_size", { w: img.naturalWidth, h: img.naturalHeight }); });
  const arrow = (by, text, label) => el("button", { type: "button", class: "photo-step", title: label, "aria-label": label,
    disabled: i + by < 0 || i + by >= list.length, onclick: () => d.step(by) }, text);
  d.replaceChildren(img,
    el("div", { class: "photo-foot" },
      list.length > 1 ? arrow(-1, "\u2190", t("photo_newer")) : null,
      list.length > 1 ? el("span", { class: "photo-size" }, (i + 1) + " / " + list.length) : null,
      list.length > 1 ? arrow(1, "\u2192", t("photo_older")) : null,
      el("span", {}, caption), size,
      el("a", { href: src, target: "_blank", rel: "noopener" }, t("photo_file")),
      el("button", { type: "button", class: "close", onclick: () => d.close() }, t("close"))));
  if (!d.open) d.showModal();
}

/// Opens the card of contact `id`; `known` is what the caller already has of it (name, phone).
export async function openPerson(id, known = {}) {
  const d = show(known.name || t("person"), el("p", { class: "empty" }, t("loading")));
  const mine = shown;
  const who = String(id);
  const [contact, stats, calls, chats] = await Promise.all([
    first("contacts", { id: Number(id) }),
    first("stats", { from: who }),
    first("calls", { with: who, summary: true }),
    call("chats", { member: who, all: true, page: 1000 }).then((r) => r.records).catch(() => []),
  ]);
  const c = contact || { id, name: known.name || "", phone: known.phone || "", client_name: "", birthday: "", in_address_book: null };
  const name = c.name || c.client_name || c.phone || t("person") + " " + id;
  const facts = el("div", { class: "facts" },
    row(t("in_viber"), c.client_name && c.client_name !== c.name ? c.client_name : ""),
    row(t("phone"), phoneLink(c.phone)),
    row(t("birthday"), c.birthday || ""),
    c.in_address_book === null ? null : row(t("address_book"), c.in_address_book ? t("yes") : t("no")),
    row(t("contact_id"), c.id),
    // a vCard without a phone is no contact
    contact && c.phone ? el("a", { class: "vcard", href: fileOf("vcf", { id: c.id, photos: true }), download: "" }, t("vcard_file")) : null);
  const talk = el("div", { class: "facts" },
    stats && stats.messages ? row(t("their_messages"), stats.messages + " (" + stats.first + " - " + stats.last + ")") : row(t("their_messages"), 0),
    calls ? row(t("calls_n"), calls.calls + " (" + t("incoming") + " " + calls.incoming + ", " + t("outgoing") + " " + calls.outgoing
      + ", " + t("missed") + " " + calls.missed + "; " + duration(calls.duration) + ")") : null,
    calls ? row(t("last_call"), calls.last) : null);
  const list = el("div", { class: "people-list" });
  for (const ch of chats) {
    list.append(el("button", { type: "button", class: "person", onclick: () => openChatOf(ch) },
      face("chat", ch.id, ch.name),
      el("span", { class: "person-body" },
        el("span", { class: "person-name" }, ch.name || "-"),
        el("span", { class: "person-meta" }, t("kind_" + ch.kind) + (ch.role && ch.role !== "member" ? ", " + role(ch.role) : "")
          + ", " + tn(ch.messages, "messages_n")))));
  }
  const pics = await photos("contact", c.id, name);
  // closed, or another view shown (Back, another card) while this one loaded
  if (!d.open || shown !== mine) return;
  show(name,
    el("div", { class: "card" }, pics, facts),
    talk,
    chats.length ? el("h3", {}, t("chats_with", { n: chats.length })) : null,
    list);
}

/// Opens a chat from a card or the members: the dialog goes, the chat opens.
async function openChatOf(chat) {
  dialog().close();
  const { openChat } = await import("/assets/messages.js");
  openChat(chat);
}

/// The name of a role in the language of the page.
function role(r) {
  const key = "role_" + r;
  const name = t(key);
  return name === key ? r : name;
}

/// Opens the card of the other person of a direct chat, or the members of a group.
export async function openChatPeople(chat) {
  if (chat.kind !== "direct") return openMembers(chat);
  try {
    const r = await call("members", { chat: String(chat.id) });
    const other = r.records.find((m) => !m.me);
    if (other) return openPerson(other.contact_id, { name: other.name, phone: other.phone });
  } catch {
    // the members then
  }
  return openMembers(chat);
}

/// Opens the card of the author of message `m` in `chat`: by its `sender_id` (the owner's for an own message), or
/// for a record without one the contact of the chat with its phone or name.
export async function openSender(chat, m) {
  if (m.sender_id != null) return openPerson(m.sender_id, { name: m.outgoing ? t("me") : m.sender, phone: m.sender_phone || "" });
  try {
    const r = await call("contacts", { chat: String(chat.id), grep: m.sender_phone || m.sender });
    const c = r.records.find((x) => (m.sender_phone && x.phone === m.sender_phone) || x.name === m.sender) || (r.records.length === 1 ? r.records[0] : null);
    if (c) return openPerson(c.id, { name: c.name, phone: c.phone });
  } catch {
    // the members then
  }
  return openMembers(chat);
}

/// Opens the members of a chat: the present ones, with "also former" the others the history knows, or the
/// joins and leaves.
export async function openMembers(chat) {
  const all = el("input", { type: "checkbox" });
  const history = el("input", { type: "checkbox" });
  const list = el("div", { class: "people-list" });
  const tools = el("div", { class: "people-tools" },
    el("label", {}, all, t("also_former")),
    el("label", {}, history, t("joins_leaves")));
  const photo = el("div", { class: "card" });
  show((chat.name || "-") + ": " + t("members"), photo, tools, list);
  photos("chat", chat.id, chat.name).then((p) => photo.append(p));
  const load = async () => {
    all.disabled = history.checked;
    list.replaceChildren(el("p", { class: "empty" }, t("loading")));
    try {
      const args = { chat: String(chat.id), page: 1000 };
      if (history.checked) args.history = true;
      else if (all.checked) args.all = true;
      const r = await call("members", args);
      list.replaceChildren();
      if (!r.records.length) list.append(el("p", { class: "empty" }, t(history.checked ? "no_changes" : "no_members")));
      for (const m of r.records) list.append(history.checked ? change(m) : member(m));
      if (r.next) list.append(el("p", { class: "empty" }, t("more_members")));
    } catch (e) {
      list.replaceChildren();
      showError(list, "error", e);
    }
  };
  all.addEventListener("change", load);
  history.addEventListener("change", load);
  load();
}

/// A member: the face, the name, the phone, the role, the messages and the last one; a click opens the card.
function member(m) {
  const me = t("me");
  const name = m.me ? me.charAt(0).toUpperCase() + me.slice(1) : m.name || m.phone || t("person") + " " + m.contact_id;
  const meta = [m.phone || "", m.role && m.role !== "member" ? role(m.role) : "", tn(m.messages, "messages_n"), m.last ? t("last_at", { time: m.last }) : ""];
  return el("button", { type: "button", class: "person" + (m.is_member === false ? " former" : ""), onclick: () => forward(() => openPerson(m.contact_id, { name: m.name, phone: m.phone })) },
    face("contact", m.contact_id, name),
    el("span", { class: "person-body" },
      el("span", { class: "person-name" }, name),
      el("span", { class: "person-meta" }, meta.filter(Boolean).join(", "))));
}

/// A join, a leave or a removal: when, who, by whom.
function change(e) {
  const by = e.by && e.by_contact_id !== e.contact_id ? " (" + t("by_whom", { name: e.by }) + ")" : "";
  return el("button", { type: "button", class: "person change", onclick: () => e.contact_id !== null && forward(() => openPerson(e.contact_id, { name: e.name })) },
    el("span", { class: "person-meta" }, e.time),
    el("span", { class: "person-body" },
      el("span", {}, t("action_" + e.action) + ": " + (e.name || "-") + by + (e.noticed ? " - " + t("noticed") : ""))));
}
