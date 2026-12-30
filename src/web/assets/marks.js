// The words of a query marked in a text found (spec 022 User Story 2): a part of the text as it is; the forms of
// the words and the words with typos by an approximation of what the search compares (it only marks).
import { el } from "/assets/app.js";
import { fold } from "/assets/i18n.js";

/// How many first letters two words share.
function shared(a, b) {
  let n = 0;
  while (n < a.length && a[n] === b[n]) n++;
  return n;
}

/// Whether `w` looks like a form of `q`: the same beginning, other endings.
function form(q, w) {
  const n = shared(q, w);
  return w === q || (n >= 3 && q.length - n <= 2 && w.length - n <= 3);
}

/// Whether `w` is `q` with the typos the search allows: none up to 3 letters, 1 up to 7, then 2.
function typo(q, w) {
  const max = q.length <= 3 ? 0 : q.length <= 7 ? 1 : 2;
  if (Math.abs(q.length - w.length) > max) return false;
  let row = Array.from({ length: w.length + 1 }, (_, i) => i);
  for (let i = 1; i <= q.length; i++) {
    const next = [i];
    for (let j = 1; j <= w.length; j++) next.push(Math.min(row[j] + 1, next[j - 1] + 1, row[j - 1] + (q[i - 1] === w[j - 1] ? 0 : 1)));
    row = next;
  }
  return row[w.length] <= max;
}

/// The places [from, to] of `text` (folded) where the words of the query are.
function places(text, words, how) {
  const same = how.forms ? form : how.fuzzy ? typo : null;
  if (same) {
    return [...text.matchAll(/[\p{L}\p{N}_]+/gu)].filter(([w]) => words.some((q) => same(q, w))).map((m) => [m.index, m.index + m[0].length]);
  }
  const out = [];
  for (let at = 0; ;) {
    const next = words.map((w) => [text.indexOf(w, at), w.length]).filter(([i]) => i >= 0).sort((a, b) => a[0] - b[0])[0];
    if (!next) return out;
    at = next[0] + next[1];
    out.push([next[0], at]);
  }
}

/// `text` with the words of `query` marked; `how` is the arguments of the search (`regex` marks nothing).
export function marked(text, query, how) {
  const words = how.regex ? [] : fold(query).split(how.forms || how.fuzzy ? /[^\p{L}\p{N}_]+/u : /\s+/).filter((w) => w.length > 1);
  if (!words.length) return [text];
  const out = [];
  let at = 0;
  for (const [from, to] of places(fold(text), words, how)) {
    out.push(text.slice(at, from), el("mark", {}, text.slice(from, to)));
    at = to;
  }
  out.push(text.slice(at));
  return out;
}
