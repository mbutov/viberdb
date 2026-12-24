# Implementation Plan: Check for a new release

**Branch**: `017-impl` | **Spec**: [spec.md](spec.md)

## Summary

A command whose check is due starts `viberdb __check-update` detached (own process group on Unix, no
window on Windows) and goes on; the child asks where `releases/latest` leads (as `upgrade`) with a
15 s limit and writes `<cache>/update.json`. Commands print one line on stderr while the release seen
is newer than the binary; `info` has `update`. Settings in `config.toml` (`base/config.rs`).

## Technical Context

- No new dependency (constitution): the config is read by a small reader of the part of TOML the
  settings need (tables, integer, string, boolean, comments); other values of keys it does not know
  are left alone, so a newer config works with an older viberdb.
- Layers: `base/config.rs` (path, reading), `setup/update.rs` (mark, due, notice, the check), `cli`
  (starts the child, prints), `cmd/info.rs` (the field).
- Tests make no requests: `.cargo/config.toml` sets `VIBERDB_NO_UPDATE_CHECK=1` for the processes
  cargo runs; the golden harness sets `XDG_CONFIG_HOME` to its temporary directory.
- A failing check records `tried` and is not started again for an hour; `checked` is written only on
  success.

## Constitution Check

- II (privacy): the network only to check for a new version and download it (amended in #172); the
  request carries only the user agent `viberdb/<version>`.
- I (read only): nothing in the Viber profile; the mark is in the private cache, `uninstall` removes it.
- V (docs in the binary): `docs` does not check and prints nothing extra.
