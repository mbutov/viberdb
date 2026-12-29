// How far an export is (spec 022 User Story 6): the form posts to the server and the browser downloads the answer;
// until it comes, the page asks by the id it sent with the form and shows a line under the header, whatever chat
// is open meanwhile.
import { el } from "/assets/app.js";
import { t } from "/assets/i18n.js";

/// The time between two questions, and how many without an answer are taken as the end of the server.
const EVERY = 700;
const MISSES = 15;

/// The id of the export shown; a new one takes its place, as the browser drops the download it waited for.
let shown = null;

/// Starts to show an export about to be posted; returns the id to post with it.
export function followExport() {
  const id = [...crypto.getRandomValues(new Uint8Array(16))].map((b) => b.toString(16).padStart(2, "0")).join("");
  shown = id;
  line = { label: null };
  show(t("export_open"), "export_cancel", stop);
  setTimeout(() => ask(id, 0), EVERY);
  return id;
}

async function ask(id, misses) {
  if (shown !== id) return;
  let d = null;
  try {
    const r = await fetch("/api/export/" + id);
    if (r.ok) d = await r.json();
  } catch {
    // the server is busy or gone: asked again
  }
  if (shown !== id) return;
  if (!d && misses >= MISSES) {
    end(t("export_failed") + " " + t("export_lost"), true);
    return;
  }
  if (d && d.phase === "done") return end(t("export_done"));
  if (d && d.phase === "stopped") return end(t("export_stopped"));
  if (d && d.phase === "failed") return end(t("export_failed") + " " + d.error, true);
  if (d) show(t("export_" + d.phase + (d.phase === "messages" && !d.of ? "_read" : ""), d), "export_cancel", stop);
  setTimeout(() => ask(id, d ? 0 : misses + 1), EVERY);
}

/// Cancels the export shown: the server stops it, and the next answer about it says so.
async function stop(e) {
  e.target.disabled = true;
  try {
    const r = await fetch("/api/export/" + shown + "/stop", { method: "POST" });
    if (!r.ok) throw new Error();
  } catch {
    e.target.disabled = false;
  }
}

/// The text of the line, its button and the name of the button's text: a new text leaves the button in place, so
/// neither a click nor the focus is lost.
let line = { label: null };

function show(text, label, act, error = false) {
  const bar = document.getElementById("export-state");
  if (line.label !== label) {
    line = { label, text: el("span"), button: el("button", { type: "button", onclick: act }, t(label)) };
    bar.replaceChildren(line.text, line.button);
  }
  line.text.className = error ? "error" : "";
  line.text.textContent = text;
  bar.hidden = false;
}

/// The last line of an export, with a button that takes it away.
function end(text, error = false) {
  shown = null;
  show(text, "close", () => { document.getElementById("export-state").hidden = true; }, error);
}
