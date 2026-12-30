// A date field in the language of the page: the date input of the browser speaks the language of the browser
// (Chrome ignores the lang of the page), so the forms use this one. A text field (DD.MM.YYYY in Russian,
// YYYY-MM-DD in English; both are read in either) with a month calendar under it, and a hidden field with the
// date as YYYY-MM-DD under the name, the form the commands take.
import { el } from "/assets/app.js";
import { language, t } from "/assets/i18n.js";

const pad = (n) => String(n).padStart(2, "0");
const iso = (y, m, d) => y + "-" + pad(m) + "-" + pad(d);

/// The date of a text in either form, as [year, month, day], or null; an empty text is "".
export function parseDate(text) {
  const s = text.trim();
  if (!s) return "";
  let r = /^(\d{4})-(\d{1,2})-(\d{1,2})$/.exec(s);
  let y, m, d;
  if (r) [y, m, d] = [r[1], r[2], r[3]].map(Number);
  else if ((r = /^(\d{1,2})[./](\d{1,2})[./](\d{4})$/.exec(s))) [d, m, y] = [r[1], r[2], r[3]].map(Number);
  else return null;
  const date = new Date(Date.UTC(y, m - 1, d));
  if (date.getUTCFullYear() !== y || date.getUTCMonth() !== m - 1 || date.getUTCDate() !== d) return null;
  return [y, m, d];
}

/// The date shown in the field, in the form of the language of the page.
function shown([y, m, d]) {
  return language() === "ru" ? pad(d) + "." + pad(m) + "." + y : iso(y, m, d);
}

/// The calendar open now: one at a time.
let open = null;

function closeCalendar() {
  if (!open) return;
  open.box.remove();
  open.input.setAttribute("aria-expanded", "false");
  open = null;
}

document.addEventListener("pointerdown", (e) => {
  if (open && !open.wrap.contains(e.target)) closeCalendar();
});

/// A date field named `name`, with the date `value` (YYYY-MM-DD) in it.
export function dateField(name, value = "") {
  const hidden = el("input", { type: "hidden", name });
  const input = el("input", {
    type: "text", class: "date", autocomplete: "off", inputmode: "numeric",
    placeholder: t("date_format"), "aria-haspopup": "dialog", "aria-expanded": "false",
  });
  const wrap = el("span", { class: "date-field" }, input, hidden);

  // the value the form was last told of: typing keeps the hidden field current (Enter submits without a change
  // event), the change event tells the form once the owner leaves the field
  let told = "";
  const set = (date, announce) => {
    hidden.value = date ? iso(...date) : "";
    input.setCustomValidity(date === null ? t("date_invalid") : "");
    input.classList.toggle("invalid", date === null);
    if (date) input.value = shown(date);
    else if (date === "") input.value = "";
    if (announce && hidden.value !== told) {
      told = hidden.value;
      hidden.dispatchEvent(new Event("change", { bubbles: true }));
    }
  };

  input.addEventListener("change", (e) => {
    e.stopPropagation();
    set(parseDate(input.value), true);
  });
  input.addEventListener("input", () => {
    const date = parseDate(input.value);
    hidden.value = date ? iso(...date) : "";
    input.setCustomValidity(date === null ? t("date_invalid") : "");
    if (date !== null) input.classList.remove("invalid");
  });
  input.addEventListener("click", () => (open && open.input === input ? closeCalendar() : calendar(wrap, input, hidden, set)));
  input.addEventListener("keydown", (e) => {
    if (e.key === "Escape") closeCalendar();
    else if (e.key === "ArrowDown" && e.altKey) calendar(wrap, input, hidden, set);
  });
  set(parseDate(value) || "", false);
  told = hidden.value;
  return wrap;
}

/// Opens the calendar of the field at the month of its date, or of today.
function calendar(wrap, input, hidden, set) {
  closeCalendar();
  const lang = language() === "ru" ? "ru" : "en";
  const chosen = parseDate(hidden.value) || null;
  const today = new Date();
  let year = chosen ? chosen[0] : today.getFullYear();
  let month = chosen ? chosen[1] : today.getMonth() + 1;
  // the week starts on Monday in Russian, on Sunday in English
  const first = lang === "ru" ? 1 : 0;
  const weekday = new Intl.DateTimeFormat(lang, { weekday: "short", timeZone: "UTC" });
  const title = new Intl.DateTimeFormat(lang, { month: "long", year: "numeric", timeZone: "UTC" });
  const box = el("div", { class: "calendar", role: "dialog", "aria-label": t("date_pick") });

  const pick = (date) => {
    set(date, true);
    closeCalendar();
    input.focus();
  };

  const draw = () => {
    const named = title.format(new Date(Date.UTC(year, month - 1, 1)));
    const head = named.charAt(0).toUpperCase() + named.slice(1);
    const days = new Date(Date.UTC(year, month, 0)).getUTCDate();
    const skip = (new Date(Date.UTC(year, month - 1, 1)).getUTCDay() - first + 7) % 7;
    const grid = el("div", { class: "cal-grid" });
    for (let i = 0; i < 7; i++) {
      // 2023-01-01 was a Sunday
      grid.append(el("span", { class: "cal-wd" }, weekday.format(new Date(Date.UTC(2023, 0, 1 + ((first + i) % 7))))));
    }
    for (let i = 0; i < skip; i++) grid.append(el("span"));
    for (let d = 1; d <= days; d++) {
      const value = iso(year, month, d);
      const cls = ["cal-day"];
      if (value === hidden.value) cls.push("chosen");
      if (value === iso(today.getFullYear(), today.getMonth() + 1, today.getDate())) cls.push("today");
      grid.append(el("button", { type: "button", class: cls.join(" "), "data-date": value, onclick: () => pick([year, month, d]) }, d));
    }
    const step = (by) => {
      month += by;
      if (month < 1) [month, year] = [12, year - 1];
      if (month > 12) [month, year] = [1, year + 1];
      draw();
    };
    box.replaceChildren(
      el("div", { class: "cal-head" },
        el("button", { type: "button", "aria-label": t("date_prev"), onclick: () => step(-1) }, "<"),
        el("span", { class: "cal-title" }, head),
        el("button", { type: "button", "aria-label": t("date_next"), onclick: () => step(1) }, ">")),
      grid,
      el("div", { class: "cal-foot" },
        el("button", { type: "button", onclick: () => pick([today.getFullYear(), today.getMonth() + 1, today.getDate()]) }, t("date_today")),
        el("button", { type: "button", onclick: () => pick("") }, t("date_clear"))));
  };

  draw();
  box.addEventListener("keydown", (e) => {
    if (e.key === "Escape") {
      closeCalendar();
      input.focus();
    }
  });
  wrap.append(box);
  input.setAttribute("aria-expanded", "true");
  open = { box, input, wrap };
}

/// The day after an ISO date: `until` of viberdb is not included, the day chosen on the page is.
export function dayAfter(date) {
  const [y, m, d] = date.split("-").map(Number);
  return new Date(Date.UTC(y, m - 1, d + 1)).toISOString().slice(0, 10);
}
