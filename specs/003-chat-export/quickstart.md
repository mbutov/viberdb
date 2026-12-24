# Quickstart: checking the chat export

Prerequisites: a build of this branch; a profile with a chat that has photos, a video, a file, a
voice message, a reply, a reaction and an edited message (the VM test chat, or the work profile for
read-only checks); a browser.

## 1. One chat (US1)

```bash
viberdb export CHAT -o /tmp/exp
ls -la /tmp/exp /tmp/exp/<chat id>        # 0700 / 0600, the layout of contracts/export-dir.md
```

- Open `/tmp/exp/index.html` with the network off: the chat, its months, the messages with photos in
  place; the browser developer tools show no requests outside `/tmp/exp` and no script errors.
- `wc -l /tmp/exp/<id>/messages.jsonl` equals the lines of `viberdb messages CHAT --reactions --format json`
  (SC-002); every `file`/`thumbnail` of `viberdb attachments CHAT` has a copy (`file_path`).

## 2. Repeat and update (US2)

- Repeat the same command: the summary says `files 0`, `already N`; the modification times of the
  copies do not change (SC-003).
- Send a message with a photo to the chat, repeat: one new message, one new file.
- Delete a message for everyone in Viber, repeat: the message stays with "deleted in Viber".
- `viberdb export OTHER -o /tmp/exp`: the second chat is added, the first unchanged (US4).
- `viberdb export CHAT -o ~/Documents` (non-empty, not an export): refused; with `--force` written,
  other files untouched.

## 3. Period and safety (US3, SC-004)

- `--since 2026-08-01 --until 2026-09-01`: only that period, only its files.
- A synthetic chat with `<script>`, `<img onerror>`, a link `javascript:` and file names with `..` and
  `/`: the page runs nothing, every copy is inside the export (`tests/export.rs`).
- Interrupt a large export (Ctrl+C) and run it again: the same result as an uninterrupted run
  (SC-006); no `*.part` files remain.

## 4. Sources

- `--backup DIR`: the same chat from a backup copy, with the files and avatars of the copy and the
  messages marked in it.
- `--plain FILE`: messages only, every attachment `no_profile`, a warning on stderr.
