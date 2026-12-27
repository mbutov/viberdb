// New messages without reloading (spec 022 User Story 4): with a profile, long polls of the `events` tool from
// its cursor; with a backup copy, waits for the copy to change (`/api/state?since=`) and loads what is new.
import { call } from "/assets/app.js";
import { bumpChat, loadChats } from "/assets/chats.js";
import { appendLive, markDeleted, refreshNewer } from "/assets/messages.js";
import { showState } from "/assets/state.js";

const pause = (ms) => new Promise((ok) => setTimeout(ok, ms));

/// Follows the source of the server for the life of the page.
export async function follow(source) {
  if (source === "backup") return followCopy();
  // a plain copy does not change: nothing to follow
  if (source === "live") return followEvents();
  return undefined;
}

async function followEvents() {
  let cursor = null;
  for (;;) {
    try {
      if (cursor === null) {
        cursor = (await call("events", {})).cursor;
        continue;
      }
      const asked = Date.now();
      const d = await call("events", { after: cursor, wait: 60, reactions: true, page: 500 });
      // an answer without events that did not wait: do not ask again at once
      if (!d.records.some((r) => r.event !== "cursor") && Date.now() - asked < 1000) await pause(5000);
      for (const r of d.records) {
        if (r.event === "cursor") continue;
        if (r.event === "deleted") markDeleted(r);
        else {
          const shown = appendLive(r);
          if (r.event === "message") bumpChat(r, true);
          else if (!shown && r.event === "edited") bumpChat(r, false);
        }
      }
      cursor = d.cursor || (d.next && d.next.after) || cursor;
    } catch {
      await pause(5000);
    }
  }
}

async function followCopy() {
  let changed = 0;
  for (;;) {
    try {
      const r = await fetch("/api/state?since=" + changed);
      const d = await r.json();
      if (changed && d.changed > changed) {
        await loadChats();
        await refreshNewer();
        showState(d);
      }
      changed = d.changed || changed;
      if (!d.changed) await pause(60000);
    } catch {
      await pause(5000);
    }
  }
}
