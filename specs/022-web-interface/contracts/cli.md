# Contract: the command line

```text
viberdb [GLOBAL OPTIONS] web [--port N] [--no-open] [--listen ADDRESS:PORT] [--password-file FILE]
viberdb web --link            print the link of the service's server (its port and kept secret)
viberdb web --new-secret      replace the kept secret: the sessions made with the old one end
viberdb backup DIR --follow --web [--port N]
viberdb install --service ... --web [--port N]
```

- The global options choose the source (`--profile`, `--backup DIR`, `--plain FILE`, `--account`, ...), as
  for every reading command.
- `web` prints on stderr: `viberdb: the history is at http://127.0.0.1:PORT/?key=... (Ctrl+C stops)`; with
  a non-loopback `--listen`, the warning of research R11 first. Nothing on stdout.
- `--port N`: that port (an error naming it when taken); default: a port the system gives (`web`), 8423
  (`--follow --web`).
- `--no-open`: do not start the browser.
- `--listen ADDRESS:PORT`: listen there; a non-loopback address needs the password of
  `VIBERDB_WEB_PASSWORD` or `--password-file`, else exit 1 with: "a password is needed to listen on the
  network: set VIBERDB_WEB_PASSWORD or --password-file".
- Exit codes: 0 after a stop by Ctrl+C or a signal; 1 when the source cannot be read, the port is taken or
  the password is missing.
- `web` is not an MCP tool and is not in `--format` output: it serves records, it does not print them.
