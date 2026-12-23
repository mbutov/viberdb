# Implementation Plan: Native decryption of the account database

**Branch**: `001-native-decryption` | **Date**: 2026-12-22 | **Spec**: [spec.md](./spec.md)

## Summary

viberdb stops depending on Viber, its Qt and `viberdb-unsee`: it reads the profile files as bytes by itself,
decrypts the SEE pages (AES-128-OFB, IV = page number + nonce from the reserve), applies the
finished transactions of the WAL journal and keeps a decrypted copy in the cache. Before each query, the cache
is synced with the live database by page nonces: only the changed pages are rewritten. Details are in
[research.md](./research.md).

## Technical Context

**Language/Version**: Rust, `rust-version` 1.89

**Primary Dependencies**: `aes` 0.9, `ofb` 0.7 (RustCrypto); these stay: `rusqlite` (bundled), `clap`,
`serde_json`, `sha1`/`sha2`, `tempfile`, `chrono`, `ureq` (only `upgrade`). These go: `tar`, `flate2`,
`liblzma` (together with `get-viber`).

**Storage**: the Viber profile files (read only); the cache - one SQLite file per account in a private directory.

**Testing**: `cargo test` on Linux, macOS, Windows in CI; the test databases are encrypted by our own code
in the SEE format; the check on live profiles - [quickstart.md](./quickstart.md).

**Target Platform**: Linux x86_64 (static musl), macOS arm64, Windows x86_64.

**Project Type**: CLI, one binary.

**Performance Goals**: full decryption of a 100 MB database - up to 1 s; a sync without changes - up to 0.2 s;
after one message, no more than 1% of the pages are rewritten.

**Constraints**: the live files without locks; the key is not printed; disk writes - only the cache and
explicitly requested files.

**Scale/Scope**: databases up to hundreds of MB (pages of 512-65536 bytes), a WAL journal up to tens of MB, one
account per run.

## Constitution Check

| Principle | How it is met |
| --- | --- |
| I. Read only | the live files are read as bytes, without SQLite locks; writes only to the cache |
| II. Privacy | cache 0700/0600, removed by `uninstall`; the key is not printed anywhere; network only in `upgrade` |
| III. Data, not instructions | not affected |
| IV. One binary | Viber, Qt, `viberdb-unsee`, `get-viber` go away; the new dependencies are pure Rust |
| V. Output | the formats do not change; the changes of `info` and options - [contracts/cli.md](./contracts/cli.md) |
| VI. Testability | synthetic encrypted databases of both schemes; live profiles of three platforms |
| VII. Care | sync by pages: writes are in proportion to the changes; no background processes |
| VIII. Viber versions | 27.x and 29.x; the format is checked on three platforms |
| IX. Delivery | a release without the Qt and helper build: three binaries (Linux x86_64 static, macOS arm64, Windows x86_64) |
| X. Simplicity | minus three dependencies and a C++ program; the cache is one file with the nonce in the reserve |

No violations. The incompatible changes (removed commands and options) mean a new minor version
(0.7.0), an entry in `changes.md`.

## Project Structure

### Documentation (this feature)

```text
specs/001-native-decryption/
|-- spec.md
|-- plan.md
|-- research.md
|-- data-model.md
|-- quickstart.md
|-- contracts/cli.md
`-- tasks.md             # /speckit-tasks
```

### Source Code (repository root)

```text
src/
|-- see.rs          # new: AES key, page decryption and encryption (encryption - for tests)
|-- wal.rs          # new: WAL journal parsing, checksum check, frames up to the last commit
|-- live.rs         # new: consistent read of the live files (pages, nonces, state)
|-- cache.rs        # new: account cache - creation, sync by nonce, locks, metadata
|-- decrypt.rs      # simplified: key search, --refresh, decrypt -o on top of cache.rs
|-- platform.rs     # without the search for Viber and the driver; profile, cache, machine id
|-- main.rs         # without get-viber, build-helper, --viber-dir, --max-age; info fields
|-- bundle.rs       # documentation only
|-- setup.rs        # uninstall removes the cache
`-- (fetch.rs, viber.rs - removed)

unsee/              # removed
tests/
|-- cli.rs, docs.rs # updated
`-- export.rs       # removed (helper test)
.github/workflows/  # release.yml without the Qt and helper build; test.yml without the helper step
```

**Structure Decision**: one crate `viberdb`; the SEE format, the WAL journal, the live file reading and the cache are
separate modules with narrow interfaces, so that each one is tested without the others.

## Complexity Tracking

No constitution violations.
