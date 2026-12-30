# Data model: A web interface to the history

The interface adds no data of the history: the pages show the JSON records of the commands (research R3).
What the server itself keeps:

## Server run

| Field | Meaning |
| --- | --- |
| source | the `SourceSpec` of the global options (profile, `--backup`, `--plain`), with the account |
| address | the socket address it listens on: `127.0.0.1:PORT` by default |
| hosts | the `Host` values it accepts: the address, `localhost:PORT`, `[::1]:PORT` (loopback only) |
| secret | 32 random bytes (hex); per run, or read from `<config>/web-secret` for the service |
| cookie | sha256 of the secret, hex: the session value every request must carry |
| password | only with a non-loopback `--listen`: a random salt and sha256(salt, password) |
| throttle | wrong passwords in a row, from any address, and the time until the next one is checked (R11) |
| calls | the connections in flight, at most 32; each a thread |

States: starting (source opened and checked, port bound) -> serving -> stopped (Ctrl+C, a signal, the end of
the session; the service: the follow loop ends). A run that cannot open its source or bind its port never
reaches "serving" and exits with 1.

## Secret file (service mode)

`<config dir>/web-secret`: one line, 64 hex digits; mode 0600 on Unix, the user's ACL on Windows; made on
the first `backup --follow --web` or `web --link`; replaced by `web --new-secret`.

## API answer

```json
{"records": [ { "...": "the record of the command, as JSON Lines gives it" } ],
 "next": 100,
 "notes": ["what the command wrote to stderr, e.g. a skipped file"],
 "cut": {"total": 71055, "shown": 200}}
```

`cut`: a search the limit cut (null otherwise).

`next` is the `offset` of the next page or null. An error: `{"error": "the text the command line would
print"}` with status 400 (bad arguments) or 500 (the source failed).

## State answer (`/api/state`)

```json
{"source": "backup", "accounts": [ { "...": "the info record of the account" } ],
 "service": "running" | "stopped" | "not installed",
 "behind": false, "changed": 1766000000000}
```

`changed` is the time the copy last changed (the manifest), for the wait of research R4.
