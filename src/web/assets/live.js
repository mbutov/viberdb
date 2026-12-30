// New messages without reloading (spec 022 User Story 4): with a profile, long polls of the `events` tool from
// its cursor; with a backup copy, waits for the copy to change (`/api/state?since=`) and loads what is new.
// One tab of the browser asks the server and tells the others: every long poll holds a connection, and a browser
// keeps at most six to a host, so a few tabs polling each would leave the pages no connection.
import { call } from "/assets/app.js";
import { bumpChat, loadChats } from "/assets/chats.js";
import { appendLive, markDeleted, refreshNewer, refreshShown } from "/assets/messages.js";
import { showState } from "/assets/state.js";

const pause = (ms) => new Promise((ok) => setTimeout(ok, ms));

/// Follows the source of the server for the life of the page.
export async function follow(source) {
  // a plain copy does not change: nothing to follow
  const ways = { backup: [followCopy, copyChanged], live: [followEvents, eventsCame] };
  if (!ways[source]) return undefined;
  const [ask, came] = ways[source];
  // without locks (a page of the network mode is not a secure context) every tab asks by itself
  if (typeof BroadcastChannel !== "function" || !navigator.locks) return ask(() => {});
  const channel = new BroadcastChannel("viberdb-live");
  channel.onmessage = (e) => came(e.data);
  // the tab that holds the lock asks; when it closes, the next one takes the lock and goes on from what it heard
  return navigator.locks.request("viberdb-live", () => ask((d) => channel.postMessage(d)));
}

let cursor = null;

/// The answer of a poll of `events`, asked here or heard from the tab that asks.
function eventsCame(d) {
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
}

async function followEvents(tell) {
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
      const heard = { records: d.records, cursor: d.cursor, next: d.next };
      eventsCame(heard);
      tell(heard);
    } catch {
      await pause(5000);
    }
  }
}

let changed = 0;

/// The state of the copy, asked here or heard from the tab that asks (`since`, the time it asked with: a tab that
/// opened later has not heard the first answer): what is new is loaded once it changed.
async function copyChanged({ d, since }) {
  const before = changed || since;
  const newer = before && d.changed > before;
  changed = d.changed || changed;
  if (newer) {
    await loadChats(undefined, true);
    await refreshNewer();
    await refreshShown();
    showState(d);
  }
}

async function followCopy(tell) {
  for (;;) {
    try {
      const since = changed;
      const r = await fetch("/api/state?since=" + since);
      const d = await r.json();
      tell({ d, since });
      await copyChanged({ d, since });
      if (!d.changed) await pause(60000);
    } catch {
      await pause(5000);
    }
  }
}
