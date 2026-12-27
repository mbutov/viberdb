# Quickstart: checking the web interface

## Automated

- `cargo test web` - the HTTP parser, the request checks (no cookie, wrong key, wrong `Host`, foreign
  `Origin`, `Sec-Fetch-Site: cross-site`), the headers of every response, `/api/call` equal to the MCP
  `tools/call` of the same arguments, `/file` refusing anything the history does not name, the ZIP of
  `/api/export` equal to the directory of `export`.
- `cargo test --test web` - the binary on the synthetic profile of `tests/support`: `viberdb --plain DB web
  --no-open --port 0` prints the link; raw TCP requests check every route of contracts/http.md and every
  refusal; Ctrl+C (a signal) stops it with 0.

## By hand (synthetic data)

1. Build: `cargo build --release`.
2. Write the synthetic history of the tests to a file: `cargo run --example demo-history -- dir/viber.db` (an
   example added by the first step over `tests/support/history.rs`, task T003), then
   `target/release/viberdb --plain dir/viber.db web`.
3. The browser opens on the list of chats. Check User Story 1 (every kind of message in the direct chat),
   User Story 2 (each filter against `viberdb --plain dir/viber.db search ...`), the language switch, a
   phone-sized window, the keyboard alone.
4. In another terminal: `curl -i http://127.0.0.1:PORT/api/tools` -> `403`;
   `curl -i -H 'Host: evil.example' 'http://127.0.0.1:PORT/?key=...'` -> `403`.
5. In the browser's developer tools (network tab): no request to any address but the server's for an hour of
   use (SC-004).

## Live (the owner's machines, counts only, no texts in reports)

- The laptop (Linux, Viber 29.7) and the VM (Windows, Viber 29.9.2): `viberdb web` on the profile; a message
  sent in the test chat appears in the open page (User Story 4); the time to the list of chats and to a chat
  of 20 000 messages (SC-001); a search compared with the command (SC-002).
- The work machine: `viberdb --backup ~/backups/viberdb web` (User Story 5, the service state);
  `backup --follow --web` in place of the service for a day (User Story 8).
- The Mac mini (macOS arm64): the same on the copy of account ...851.
