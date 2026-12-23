# Contract: command line

Changes of the interface of viberdb in this feature. Everything else stays.

## `docs [TOPIC] [--full] [--section TITLE]`

| Argument | Meaning |
| --- | --- |
| `TOPIC` | `schema`: the documentation of the database in full - the pages Database, Codes, Queries and Viber versions |

`TOPIC` conflicts with `--full` and `--section`; another value is refused by clap with the list of
values (exit code 1). The MCP tool `docs` takes `topic` with the same values.

## `info`

| Field | Change |
| --- | --- |
| `schema_version` | a number for a schema `N.0.0.0`; the string for a string schema (`"13.9.0.2"`); null without `Versions` |
| `schema_described` | true for the schemas the documentation describes: `13.9.0.2`, 18, 40, 48, 51, 59, 60, 67, 69, 83, 85 |

## Message records

| Field | Change |
| --- | --- |
| `type` | codes 66, 67, 69 (group members added or removed) are `service`, no longer `deleted` (66) or `type67`, `type69` |

`--deleted` and `search --type deleted` find only code 72 (and the marks of a backup copy).
