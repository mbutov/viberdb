// The web interface of viberdb (spec 022). The history goes into the page only as text: elements are made
// with the DOM API and filled with textContent, never parsed as markup (FR-014).
import { setLanguage, language, t } from "/assets/i18n.js";
import { goHome, loadChats, openWanted, reopenChat } from "/assets/chats.js";
import { openContacts } from "/assets/contacts.js";
import { parseSearch, startSearch } from "/assets/search.js";
import { follow } from "/assets/live.js";
import { loadState } from "/assets/state.js";

/// Calls a tool of the server (the MCP tools, research R3): {records, next, notes, cursor}.
export async function call(tool, args = {}) {
  const r = await fetch("/api/call/" + encodeURIComponent(tool), {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(args),
  });
  let d;
  try {
    d = await r.json();
  } catch {
    throw new Error("HTTP " + r.status);
  }
  if (!r.ok || d.error) throw new Error(d.error || "HTTP " + r.status);
  return d;
}

/// An element with attributes (a function for `on...`) and children (strings become text).
export function el(tag, attrs = {}, ...children) {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) {
    if (v === undefined || v === null || v === false) continue;
    if (k.startsWith("on")) e.addEventListener(k.slice(2), v);
    else if (k === "class") e.className = v;
    else e.setAttribute(k, v === true ? "" : String(v));
  }
  for (const c of children.flat()) {
    if (c === null || c === undefined || c === false) continue;
    e.append(c instanceof Node ? c : document.createTextNode(String(c)));
  }
  return e;
}

/// Names the view in the address, a new entry of the browser's history: "Back" returns to the view before it.
export function goTo(hash) {
  if (window.location.hash !== hash) window.history.pushState(null, "", hash);
}

/// Names the view shown in the address again (its filters changed), in the same entry of the history.
export function renameView(hash) {
  if (window.location.hash !== hash) window.history.replaceState(null, "", hash);
}

/// The main pane, emptied, for a view.
export function mainPane() {
  const m = document.getElementById("main");
  m.replaceChildren();
  return m;
}

/// An error in plain words in `where`.
export function showError(where, prefix, err) {
  where.append(el("p", { class: "error", role: "alert" }, t(prefix) + " " + (err && err.message ? err.message : err)));
}

/// The picture of a chat or contact, or its first letter when there is none.
export function face(what, id, name) {
  const letter = el("span", { class: "face", "aria-hidden": "true" }, ([...(name || "").trim()][0] || "?").toUpperCase());
  const img = el("img", { class: "face", alt: "", loading: "lazy", src: "/avatar/" + what + "/" + encodeURIComponent(id) });
  img.addEventListener("error", () => img.replaceWith(letter));
  return img;
}

let about = null;
let following = false;

/// The version (a link to the changes of the versions), the site in the language of the page, and a newer release
/// with the way to update to it.
async function loadAbout() {
  try {
    about = await (await fetch("/api/about")).json();
  } catch {
    return;
  }
  if (!following) {
    following = true;
    follow(about.source);
  }
  const site = about.site + (language() === "ru" ? "ru/" : "");
  const version = document.getElementById("version");
  version.textContent = about.version;
  version.title = t("changes");
  version.href = site + "changes/";
  const logo = document.getElementById("site-logo");
  logo.href = site;
  logo.title = t("site");
  const bar = document.getElementById("update");
  bar.replaceChildren();
  bar.hidden = !about.latest;
  if (!about.latest) return;
  const vars = { new: about.latest, old: about.version };
  bar.append(el("span", {}, t("update_out", vars)));
  if (about.upgrade === "npm") bar.append(el("code", {}, t("update_npm") + " " + about.npm_command));
  else bar.append(el("button", { onclick: () => upgrade(vars) }, t("update_button")));
}

async function upgrade(vars) {
  if (!window.confirm(t("update_confirm", vars))) return;
  const bar = document.getElementById("update");
  bar.replaceChildren(el("span", {}, t("updating")));
  try {
    const r = await fetch("/api/upgrade", { method: "POST" });
    const d = await r.json();
    if (!r.ok || d.error) throw new Error(d.error || "HTTP " + r.status);
    if (!d.changed) {
      bar.replaceChildren(el("span", {}, d.text));
      return;
    }
    bar.replaceChildren(el("span", {}, t("restarting", vars)));
    waitForVersion(vars.old);
  } catch (e) {
    bar.replaceChildren(el("span", { class: "error" }, t("update_failed") + " " + e.message));
  }
}

/// Reloads the page once the server answers with another version than `old`.
function waitForVersion(old) {
  setTimeout(async () => {
    try {
      const d = await (await fetch("/api/about")).json();
      if (d.version !== old) {
        window.location.reload();
        return;
      }
    } catch {
      // the server is restarting
    }
    waitForVersion(old);
  }, 1000);
}

function init() {
  const select = document.getElementById("lang");
  select.value = language();
  select.addEventListener("change", () => {
    setLanguage(select.value, true);
    if (!reopenChat()) openAddress();
    loadChats();
    loadAbout();
    loadState();
  });
  setLanguage(language());
  document.getElementById("search-form").addEventListener("submit", (e) => {
    e.preventDefault();
    startSearch(document.getElementById("search-text").value);
  });
  loadChats();
  loadAbout();
  loadState();
  setInterval(loadAbout, 3600 * 1000);
  openAddress();
  // the address changed by "Back", a bookmark, a link or by hand: the page itself changes it without this event
  window.addEventListener("hashchange", () => {
    if (window.location.hash === "") goHome();
    else if (!openWanted()) openAddress();
  });
}

/// Opens the address book or the search the address names; a chat opens with the list of chats.
function openAddress() {
  if (window.location.hash === "#contacts") openContacts();
  const wanted = parseSearch(window.location.hash);
  if (wanted) {
    document.getElementById("search-text").value = wanted.text;
    startSearch(wanted.text, wanted.values);
  }
}

init();
