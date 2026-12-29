---
title: "How to export Viber chats from a computer to HTML, text or JSON"
description: "Export Viber Desktop chat history on Linux, macOS and Windows: a chat with photos and files to HTML pages, messages to text, TSV or JSON, contacts to vCard or CSV, from the command line or the browser."
---

# How to export Viber chats from a computer

viberdb, a free open source program, writes the chats of Viber Desktop as HTML pages with photos, videos and
files. The pages open in any browser, without Viber and without viberdb. Everything stays on your computer.
It exports what Viber Desktop has: messages that are only on the phone are not there.

## Export a chat to HTML

[Download viberdb](index.md#installation), then:

```bash
viberdb chats                                             # the names of the chats
viberdb export "Alice" -o ./alice                         # one chat
viberdb export "Family" "Cottage" -o ./viber              # several chats
viberdb export "Alice" --since 2026-01-01 -o ./alice-2026 # a period
```

Open `index.html` in the directory: a page for every month, with replies, reactions, photos and videos in
place. The same command run again adds the new messages. Details are in [export of chats](index.md#export-of-chats).

## Export chats in the browser, without commands

`viberdb web` opens the history in the browser. "Export" in a chat downloads an archive with the same pages;
"Export several chats" over the list lets you tick the chats and set the period.

![The export of several chats: the ticked chats, the period, the archive (made-up data)](assets/web-several.png)

## Save a chat as PDF

Export the chat to HTML, open the page of a month and print it in the browser with "Save as PDF".

## Export messages to text, TSV or JSON

```bash
viberdb messages "Alice" > alice.txt                    # text
viberdb --format tsv messages "Alice" > alice.tsv       # a table for a spreadsheet
viberdb --format json messages "Alice" > alice.jsonl    # JSON Lines for a program
```

The fields are described in [message records](index.md#message-records).

## Export the photos and files of a chat

```bash
viberdb attachments "Family" --copy-to ./photos
```

Only the files Viber downloaded to the computer can be copied. See [attachments](index.md#attachments).

## Export Viber contacts

```bash
viberdb contacts -o contacts.vcf     # vCard for a phone or a mail program
viberdb contacts -o contacts.csv     # a table
```

See [address book](index.md#address-book).

## Export once or keep a backup

An export is for reading and sharing one conversation. To keep the whole history, also what is deleted in
Viber later, make a [backup copy](index.md#backup-copy): `viberdb backup DIR`. To open the database in other
programs, [decrypt viber.db](decrypt-viber-db.md).
