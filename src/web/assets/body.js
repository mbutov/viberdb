// What a message shows by its type: its text with links, its picture, player or file.
import { el } from "/assets/app.js";
import { t } from "/assets/i18n.js";

/// The address of the file (or thumbnail) of a message.
function fileUrl(m, thumb) {
  const q = new URLSearchParams({ chat: m.chat_id, ts: m.ts, token: m.token || "" });
  if (thumb) q.set("thumb", "1");
  return "/file?" + q;
}

/// An address without the punctuation of the sentence after it; a closing bracket stays when the address opened it
/// (as `links` of viberdb takes it).
function trimmed(url) {
  const count = (s, c) => s.split(c).length - 1;
  for (let u = url; ; u = u.slice(0, -1)) {
    const last = u.slice(-1);
    const open = { ")": "(", "]": "[", "}": "{" }[last];
    if (open ? count(u, open) >= count(u, last) : !".,;:!?".includes(last) || !last) return u;
  }
}

/// A text with its web addresses as links that open on a click, in a new tab, without a referrer.
function linked(text) {
  const out = [];
  const re = /https?:\/\/[^\s<>"'«»]+/gi;
  let at = 0;
  for (const r of String(text).matchAll(re)) {
    const url = trimmed(r[0]);
    out.push(text.slice(at, r.index));
    out.push(el("a", { href: url, target: "_blank", rel: "noopener noreferrer" }, url));
    at = r.index + url.length;
  }
  out.push(text.slice(at));
  return out;
}

function sizeText(n) {
  const b = Number(n);
  if (!b) return "";
  if (b < 1024) return b + " B";
  if (b < 1048576) return (b / 1024).toFixed(1) + " KB";
  if (b < 1073741824) return (b / 1048576).toFixed(1) + " MB";
  return (b / 1073741824).toFixed(1) + " GB";
}

/// The file is not there: a line instead of `node`.
const missing = (node) => node.replaceWith(el("div", { class: "missing" }, t("file_missing")));

/// Opens the file of a message in a new tab; when it is not there, says so under `node` instead.
async function openFile(m, node) {
  const url = fileUrl(m, false);
  const r = await fetch(url, { method: "HEAD" }).catch(() => null);
  if (!r || r.status !== 404) window.open(url, "_blank", "noopener,noreferrer");
  else if (!node.nextElementSibling?.classList.contains("missing")) node.after(el("div", { class: "missing" }, t("file_missing")));
}

/// Seconds as H:MM:SS or M:SS.
export function duration(s) {
  const n = Math.round(Number(s) || 0);
  const h = Math.floor(n / 3600);
  const m = Math.floor((n % 3600) / 60);
  const sec = String(n % 60).padStart(2, "0");
  return h ? h + ":" + String(m).padStart(2, "0") + ":" + sec : m + ":" + sec;
}

/// The player of a voice message, an audio or a video.
function player(tag, m) {
  const p = el(tag, { class: tag, controls: true, preload: "metadata", src: fileUrl(m, false) });
  p.addEventListener("error", () => missing(p));
  return p;
}

/// The picture of a photo, video or gif: its thumbnail, the file when there is none (of a video in a player),
/// "missing" at the end.
function picture(m) {
  const img = el("img", { class: "thumb", alt: m.file_name || "", loading: "lazy", src: fileUrl(m, true) });
  const open = el("button", { type: "button", class: "photo-open", title: t("full_size"), onclick: () => openFile(m, open) }, img);
  let triedFile = false;
  img.addEventListener("error", () => {
    if (m.type === "video") open.replaceWith(player("video", m));
    else if (!triedFile) {
      triedFile = true;
      img.src = fileUrl(m, false);
    } else missing(open);
  });
  return open;
}

function fileLink(m) {
  const name = m.file_name || t("open_file");
  const link = el("a", { class: "file", href: fileUrl(m, false), target: "_blank", rel: "noopener noreferrer",
    onclick: (e) => {
      e.preventDefault();
      openFile(m, link);
    } }, name + (m.file_size ? " (" + sizeText(m.file_size) + ")" : ""));
  return link;
}

/// The name of a type in the language of the page; of a type Viber's tables do not name, its code too.
function typeName(type) {
  const name = t("pt_" + type);
  return name === "pt_" + type ? t("unknown_kind", { type }) : name.charAt(0).toUpperCase() + name.slice(1);
}

/// The body of a message by its type.
export function body(m) {
  const parts = [];
  switch (m.type) {
    case "photo": case "video": case "gif": case "image":
      parts.push(picture(m));
      break;
    case "voice": case "audio":
      parts.push(player("audio", m));
      break;
    case "file":
      parts.push(fileLink(m));
      break;
    case "sticker":
      parts.push(el("div", { class: "text" }, t("sticker") + (m.text ? " " + m.text : "")));
      return parts;
    case "call":
      parts.push(el("div", { class: "text" }, [t("call"), m.outgoing ? t("call_out") : t("call_in"),
        m.call_outcome ? t("outcome_" + m.call_outcome) : "",
        m.duration ? t("duration") + " " + duration(m.duration) : ""].filter(Boolean).join(", ")));
      return parts;
    case "deleted":
      parts.push(el("div", { class: "missing" }, t("deleted_message")));
      return parts;
    default:
  }
  if (m.text) parts.push(el("div", { class: "text" }, linked(m.text)));
  else if (!parts.length) parts.push(el("div", { class: "missing" }, typeName(m.type)));
  return parts;
}
