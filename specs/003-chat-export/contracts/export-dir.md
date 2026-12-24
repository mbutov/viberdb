# Contract: the export directory

What a reader of an export (a person with a browser, a script reading JSON Lines) may rely on. The
layout and the files are in [research.md](../research.md) R2, the fields in
[data-model.md](../data-model.md).

## Pages

- `DIR/index.html` lists the chats: picture or initials, name, kind, number of messages, period, a
  link to `<chat id>/index.html`.
- `<chat id>/index.html`: the chat picture, the members (groups), the export details, the months
  with their message counts as links to `YYYY-MM.html`.
- `YYYY-MM.html`: the messages of the month in time order; links to the previous and next month and
  to the chat page. Each message has the anchor `m<key>`; a reply links to the anchor of its original
  when the original is in the export (another month - another page), else shows only the quote.
- A message shows: time, author (groups), text, the reply quote, the attachment (an image or a video
  in place, other files as a link with the original name as text), the marks "edited", "forwarded",
  "deleted in Viber <time>", "file not downloaded <name> <size>", "thumbnail only", "sticker",
  reactions with counts (and names in groups). Calls, pins and service messages are one line.
- Every page carries the Content-Security-Policy of R4: no scripts, no requests outside the export
  directory; message links open only on a click.

## Machine-readable

- `<chat id>/messages.jsonl` - one record a line, UTF-8; the fields of `messages --format json` keep
  their names and order; new fields are only added (constitution V).
- `<chat id>/export.json`, `DIR/viberdb-export.json` - JSON objects of data-model.md.

## Stability between runs

- The chat subdirectory, the copy names and the message anchors do not change.
- A file already copied is not written again; a message never disappears from the export (it gets the
  deletion mark instead, FR-015).
