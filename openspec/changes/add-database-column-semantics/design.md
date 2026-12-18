# Design

## Context

A database is `schema.toml` plus `tables/<name>.csv` in `vault/<uuid>/`
(`core/src/database.rs`, `core/src/database_edit.rs`). A column is
`{ name, type, ref }`, and the six types are checked in two places that must
agree: core (`check_value`) and the UI (`src/lib/viewers/database/types.ts`),
both tested against `core/tests/fixtures/database-values.json`. Cells are
stored with `escape_cell`: a line break is written as `\n`, a backslash as
`\\`, so every row is one line of the file.

The semantic index (`core/src/semantic/`) builds one named graph per object
from `meta.ttl`, `annotations.ttl`, `page.md` and `ontology.ttl`, and the
catch-up step compares file stamps of `INDEXED_FILES`. Databases contribute
only their `meta.ttl`. Prefixed names are resolved with `prefix_map.rs`
(the vault's `cerbo.toml` plus the built-in `schema`, `foaf`, `dcterms`,
`skos`, `rdf`, `rdfs`, `owl`, `xsd`).

## Goals / Non-Goals

**Goals:**
- Keep the storage type (how a value is written and edited) and the meaning
  (what it is in RDF) as separate attributes of a column.
- Every new attribute is optional; an old `schema.toml` reads unchanged.
- Rows and schemas become queryable with SPARQL without a second store.

**Non-Goals:**
- Computed columns, option colours, unit conversion.
- Links from pages to single rows, row backlinks.
- Refusing a write because a value is not of the column's `class`.
- Bundling QUDT or adding built-in prefixes.
- Reading SHACL shapes back into `schema.toml`.

## Decisions

### D1. Storage type and meaning are separate fields

```
column = storage            + meaning (optional)
         type, multiple,      property  (what the column says about a row)
         ref, unit, options   class     (what the values are)
                              unit_iri, options[].iri
```

RDF classes describe what a thing is, not how its value is written; XSD
datatypes describe literals only and have no enumerations or units. So `type`
stays Cerbo's own and maps to XSD when exported (D6), and meaning follows the
SHACL split of a property shape into `sh:path`, `sh:datatype`/`sh:class` and
`sh:in`. Alternative rejected: using an RDF class or XSD IRI as `type` —
it cannot say `enum`, `ref` or `multiple`, and would make the grid depend on
ontology lookups.

### D2. Enum is a closed list in the schema; open lists are typed pages

An `enum` keeps `options = [{ value, iri? }]` in `schema.toml`. A list that
grows with the vault ("all my GPUs") is a `page` column with `class`; its
picker lists pages of that class and creates new ones (decision B of the
discussion of 2026-12-18). This keeps one place for each thing: an option is
a label, a thing with notes is a page. Alternative rejected: options pointing
at pages, which duplicates the page as an option and needs a schema edit for
every new item.

Pages of a class come from the semantic index:
`?p rdf:type/rdfs:subClassOf* <class>`. When the index is busy or not built,
the picker lists all pages with a note, so editing never blocks on the index.

### D3. Multiple values: one value per line, inside the existing escape

A multiple cell's value is its values joined by `\n`. The file form does not
change: `escape_cell` writes the line breaks as `\n`, so the row stays on one
line and the row-by-row merge works as before. Values of the multiple types
(option values, row ids, `cerbo:///` links) never contain a line break; option
values are forbidden to. Alternatives rejected: `;` or `,` (need their own
escaping, collide with option text), a JSON array in the cell (unreadable in
CSV, `""` quoting everywhere).

```
schema: Tags (enum, multiple)      UI: [gpu] [linux]
file:   r1,Workstation,gpu\nlinux  value: "gpu\nlinux"
```

### D4. Value rules (core and UI, one fixture)

| type       | valid non-empty value                                         |
|------------|---------------------------------------------------------------|
| `datetime` | `YYYY-MM-DDTHH:MM[:SS[.f+]]` + optional `Z`/`±HH:MM`, real date and time |
| `duration` | ISO 8601 `P[nY][nM][nW][nD][T[nH][nM][n[.f]S]]`, at least one part |
| `url`      | absolute URL with a scheme (`scheme:` then non-empty, no spaces) |
| `email`    | one `@`, non-empty local part, domain with a dot, no spaces   |
| `enum`     | equal to one option value                                     |
| `file`     | `cerbo:///<uuid>` of a live `Attachment` object               |

`multiple`: each line valid, no repeats. `datetime` keeps the person's offset
as written; the grid converts to local time only for display. `duration`
accepts `h:mm` in the UI only and stores ISO 8601; core accepts ISO only. All
cases go into `database-values.json` so core and UI cannot drift.

### D5. Schema model keeps what it does not know

`Column` and the table entry gain the new optional fields plus a
`#[serde(flatten)] extra: toml::Table`, so attributes written by a newer Cerbo
survive a write by this one. An older Cerbo on another device will still drop
them on its next write of that schema; this is accepted (the vault's git
history keeps them) and is the reason to keep them from now on.

### D6. Graph of a database

The database's named graph `cerbo://V/D` gets, besides `meta.ttl`:

```
<D#row/Hardware/0193…>  a <D#table/Hardware>, schema:Product ;
    rdfs:label "Workstation" ;
    hw:gpu hw:RTX4090 ;                       # enum option with iri
    <D#column/Hardware/VRAM> "24"^^xsd:decimal .
hw:RTX4090 a hw:GPU .                         # enum column class

<D#shape/Hardware> a sh:NodeShape ; sh:targetClass <D#table/Hardware> ;
  sh:property [ sh:path hw:gpu ; sh:name "GPU" ; sh:order 1 ;
                sh:nodeKind sh:IRIOrLiteral ; sh:class hw:GPU ;
                sh:in ( hw:RTX4090 "RX 7900 XTX" ) ; sh:maxCount 1 ] .
```

The shapes agree with the values: a `number` shape says
`sh:or ( [ sh:datatype xsd:decimal ] [ sh:datatype xsd:double ] )`, and an
`enum` shape says `sh:nodeKind sh:IRI` only when every option has an `iri`,
else `sh:IRIOrLiteral`. A row without an id (a CSV not yet given ids by
`assignIds`) is named by its position, `#row/<table>/~<n>`, which changes when
rows move; give the rows ids to get stable IRIs. A change to the vault's prefix
map reindexes every database, since their names resolve through it.

Datatypes: `string` → `xsd:string`, `number` → `xsd:decimal` (`xsd:double`
with an exponent), `bool` → `xsd:boolean`, `date` → `xsd:date`, `datetime` →
`xsd:dateTime`, `duration` → `xsd:duration`; `url`, `email` (`mailto:`),
`ref`, `page`, `file` and enum options with `iri` are IRIs. Invalid stored
cells are left out. The unit of a column is `qudt:hasUnit` on its property
shape, not per value: values stay plain numbers that SPARQL can compare.
Property shapes use blank nodes, rebuilt with the rest of the graph on each
reindex. Fragment IRIs keep every triple inside the database's own graph, so
replacing the object's graph replaces all of it.

### D7. Index catch-up covers database files

`INDEXED_FILES` is per object file name; database tables are a folder. The
stamp of an object gains one extra entry: a combined stamp of `schema.toml`
and every `tables/*.csv` (count, newest mtime, total size). The fingerprint
format magic goes to `CFP3`, so the first run after the update re-checks
every object once. Writes through `database_edit` reindex the database like
a page write.

### D8. API shape

`database_read` returns the new attributes as written (prefixed names, not
expanded), so an agent can write them back. `database_edit` gains
`updateColumn` (any of `type`, `multiple`, `unit`, `unit_iri`, `property`,
`class`, `options`, `ref`; `setColumnType` stays as an alias),
`renameOption` and `setTableClass`; multiple cells take an array or a
string with line breaks. The Tauri commands mirror the same edits.

### D9. UI

The column dialog gets the new types in `COLUMN_TYPES`, a Multiple switch for
`enum`/`ref`/`page`/`file`, Unit for `number`, an options editor for `enum`,
and a collapsed "Meaning" section (property, class with a picker over
`ontology_types` of the vault's ontologies, unit IRI). Multiple cells render
as chips. All built from shadcn-svelte components (`OptionSelect`, a
combobox for pickers), no native `<select>`. On a phone the row form gets the
same editors and the dialog keeps its footer reachable.

## Risks / Trade-offs

- [Big tables bloat the index] → one triple per non-empty cell; a 10 000-row,
  10-column table is ~100 000 triples, fine for Oxigraph. No limit now; revisit
  if reindexing a database becomes slow.
- [Old Cerbo on another device drops new attributes] → D5; note it in the
  release notes.
- [Class picker depends on the index] → falls back to all pages (D2).
- [`xsd:duration` with months and days is only partly ordered] → SPARQL
  comparisons of such values may be undefined; durations in hours and
  minutes compare fine. Accepted.
- [Renaming a column changes its default property IRI] → queries should use
  `property` for stable names; the dialog suggests setting one.

## References

- SHACL property shapes, `sh:in`, `sh:class`, `sh:datatype`, `sh:maxCount`,
  `sh:name`, `sh:order`: https://www.w3.org/TR/shacl/ and the SHACL 1.2 draft
  https://www.w3.org/TR/2026/WD-shacl12-core-20260331/
- QUDT unit vocabulary (`http://qudt.org/vocab/unit/`), e.g.
  https://qudt.org/vocab/unit/GigaBYTE
- XSD `dateTime` and `duration` in Oxigraph's datatypes:
  https://docs.rs/oxsdatatypes/
