# Proposal

## Why

Database columns know only six storage types, and their data stays outside the
vault's knowledge graph. A column cannot say what it means ("this is the GPU of
a computer"), a table cannot say what its rows are, and SPARQL and agents
cannot see a single row. Lists of choices, links to many pages, files,
amounts with a unit and durations have no type at all.

## What Changes

- New column types: `enum` (one of the options listed in `schema.toml`),
  `url`, `email`, `datetime`, `duration` (ISO 8601) and `file` (an Attachment
  object).
- `multiple = true` on `enum`, `ref`, `page` and `file` columns: a cell holds
  several values, one per line (stored with the file's existing `\n` escape).
  An `enum` with `multiple` is what other tools call tags.
- `unit` on `number` columns: the symbol shown after the value ("GiB", "EUR"),
  and an optional `unit_iri` that names the unit in the graph (e.g. QUDT).
- Semantic annotation, all optional, in the vault's prefixed names:
  - `class` on a table: what each row is (`schema:Product`);
  - `property` on a column: what the column means (`hw:gpu`);
  - `class` on a `ref`, `page`, `file` or `enum` column: what its values are
    (`hw:GPU`); for a `page` column it narrows the picker to pages of that
    class and offers to create one;
  - `iri` on an `enum` option: the individual the option stands for.
- Switching a column to `enum` with no options takes the column's distinct
  values as options; renaming an option rewrites the cells that use it.
- Databases enter the semantic graph index: every row is a resource with its
  table class, one triple per non-empty value (typed XSD literals or IRIs),
  and each table's columns as a SHACL shape.
- `database_read` and `database_edit` (MCP) read and change all of the above;
  the man page and the agent guides describe it.

## Capabilities

### New Capabilities
- `database-semantics`: what tables, columns and options mean in RDF terms, and
  how a database's schema and rows appear in the vault graph.

### Modified Capabilities
- `database-object`: the `schema.toml` layout gains the new column and table
  attributes.
- `database-editing`: new column types and their values, multiple values,
  units, enum options, page picker narrowed by class, column dialog.
- `agent-database-tools`: read and edit the new attributes.
- `semantic-graph-index`: databases' tables and rows are part of the index.

## Non-goals

- Formula, rollup and other computed columns.
- Option colours, per-cell units, unit conversion, currency rates.
- Links from a page to a single row (`cerbo:///<db>#…` in `page.md`).
- Checking a cell against `class` when it is saved: class narrows pickers and
  marks cells, it never refuses a write.
- A bundled QUDT ontology or new built-in prefixes.
- Importing SHACL shapes into a database schema.

## Impact

- `core/src/database.rs`, `core/src/database_edit.rs`: schema model, value
  rules, edits, option rename.
- `core/src/semantic/`: database triples, fingerprints of `schema.toml` and
  `tables/*.csv`.
- `src/lib/viewers/database/`: types, cells, column dialog, pickers, phone form.
- `core/tests/fixtures/database-values.json`: shared value rules.
- MCP tools, `core/src/guide.rs` and generated skills, `cli/man/cerbo.md`.
- e2e specs for desktop and phone.
