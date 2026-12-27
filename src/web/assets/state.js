// Is the history safe? (spec 022 User Story 5): the backup copy - when it was updated, how many messages and
// messages deleted in Viber it keeps - and whether the backup service runs, on the first screen.
import { el } from "/assets/app.js";
import { t } from "/assets/i18n.js";

const DAY = 24 * 3600 * 1000;

/// The time of a "YYYY-MM-DD HH:MM:SS" text (local), 0 when it is none.
function when(text) {
  const d = text ? new Date(String(text).replace(" ", "T")) : null;
  return d && !Number.isNaN(d.getTime()) ? d.getTime() : 0;
}

/// Shows the state of `/api/state` in the panel of the first screen.
export function showState(state) {
  const box = document.getElementById("state");
  if (!box) return;
  const live = state.info && !state.info.backup ? state.info : null;
  const copy = state.info && state.info.backup ? state.info : state.copy;
  const parts = [];
  if (copy && copy.accounts) {
    parts.push(el("p", {}, t("copy_updated") + " " + (copy.updated || "-") + " (" + copy.backup + ")"));
    for (const a of copy.accounts) {
      parts.push(el("p", { class: "account" }, (a.nick || a.id) + ": " + a.messages + " " + t("messages_n") + ", "
        + a.deleted + " " + t("kept_deleted") + ", " + a.files + " " + t("files_n")));
    }
    if (live && live.last_event && when(live.last_event) - when(copy.updated) > DAY) parts.push(el("p", { class: "warn" }, t("copy_behind")));
  } else {
    parts.push(el("p", { class: "warn" }, t("no_copy")), el("code", {}, "viberdb install --service backup DIR --web"));
  }
  const service = (state.info && state.info.service) || null;
  if (service && service.running) parts.push(el("p", {}, t("service_running")));
  else if (copy && copy.accounts) parts.push(el("p", { class: "warn" }, t("service_stopped")), el("code", {}, "viberdb install --service backup " + (copy.backup || "DIR") + " --web"));
  box.replaceChildren(el("h2", {}, t("state_title")), ...parts);
}

/// Loads the state once.
export async function loadState() {
  try {
    showState(await (await fetch("/api/state")).json());
  } catch {
    // the panel stays empty
  }
}
