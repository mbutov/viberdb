# Data Model: Viber database schema documentation for `sql` queries

## Schema version (`viber::schema`)

- The last row of `Versions` (by rowid): `N.0.0.0` for the integer steps of Viber (18 and later), a
  string step for older databases (`13.9.0.2`).
- A number (`schema::version`) only for `N.0.0.0` or `N`; the string itself otherwise.
- Described: `13.9.0.2`, 18, 40, 48, 51, 59, 60, 67, 69, 83, 85 (`versions.md`). Read by viberdb: 69,
  83, 85 (`schema::KNOWN`; the tables are told by `Events.MessageType`).

## Page of the documentation

- `docs/<lang>/<page>.md`, `<lang>` in `en`, `ru`; the same headings in both (`tests/docs.rs`).
- Pages of the schema: `schema`, `codes`, `queries`, `versions`, in this order in `llms-full.txt`
  after `index`, `changes`, `keys`, and alone in `docs schema`.

## Code (`docs/{en,ru}/codes.md`)

- A row of a table: the value (a number, a bit, a string or a JSON key), its meaning, the schemas or
  Viber versions where it occurs, the word viberdb prints (message types), the source.
- Source: `seen: <platforms and versions>`, `binary` (not checked on data) or `unknown`.

## Sample (`docs/{en,ru}/queries.md`)

- `### N. <task>` (N from 1 to 10), the task in one sentence, SQL blocks, the result columns.
- An SQL block: the first line `-- schema 69`, `-- schemas 83, 85` or `-- schemas 69, 83, 85`, then
  one SELECT; each of 69, 83, 85 in exactly one block of a sample.
- The expected output: `tests/golden/samples/<N>.tsv`, the same for every schema.

## Transition (`docs/{en,ru}/versions.md`)

- From a described schema to the next one: the steps of Viber it runs, the tables, columns, indexes
  and triggers it changes, the data it moves, what Viber drops.
