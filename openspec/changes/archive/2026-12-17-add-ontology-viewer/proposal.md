# Proposal: Ontology viewer and ontology storage as data

## Why

An Ontology object opens as a Markdown page, but the page holds whatever the
import downloaded (Turtle or RDF/XML text) or a generated list of types. No
one parses an imported file, so its classes are invisible to the app, to
`ontology_types` and to SPARQL. The page layout is a leftover of the first
object store (May 2026), where every object had a `page.md`; databases have
since become data objects, ontologies have not.

## What Changes

- **BREAKING (storage)**: an Ontology object keeps its vocabulary in
  `ontology.ttl` (Turtle) next to `meta.ttl`, and has no `page.md`. `meta.ttl`
  holds only the object's own metadata.
- Importing an ontology (`cerbo import-ontology`, the MCP `ontology_import`,
  the bundled Schema.org and FOAF of `cerbo init`) parses the downloaded file
  with Oxigraph (Turtle, N-Triples, N-Quads, TriG, RDF/XML, JSON-LD) and
  writes it as Turtle. A file that is not RDF is refused; nothing is created.
- A vault-owned vocabulary (`ontology_create`, `ontology_add_type`) and the
  ontology of a vault import write their declarations to `ontology.ttl`.
- On open (desktop, daemon, CLI) an Ontology object of the old shape is moved
  to the new one: declarations from `meta.ttl`, or an imported `page.md` that
  parses as RDF, go to `ontology.ttl`, and the `page.md` is removed. A
  `page.md` that is not RDF is left alone, with a warning.
- The semantic index reads `ontology.ttl` into the object's graph, so a
  vocabulary's classes can be queried with SPARQL.
- `ontology_types` lists every declared class and property of any ontology
  with an object, imported ones included (OWL and RDFS declarations, with
  `schema:domainIncludes`/`rangeIncludes`).
- New ontology viewer in the editor area with two views:
  - **Tree**: the class hierarchy as an indented tree with search, and a card
    for the selected class (label, description, IRI, parents, subclasses,
    properties, and the vault's pages annotated with it); properties listed
    too.
  - **Schema**: a node-link diagram of the classes, subclass edges and
    domain → range property edges, for the selected class's neighbourhood or
    the whole vocabulary.
  - A vault-owned vocabulary offers "Add type".
- The Ontology object kind gets its own right panel: Links, Agent, History.

## Capabilities

### New Capabilities

- `ontology-viewer`: how an Ontology object is shown: the tree view, the
  schema view, the class card, its usage in the vault, adding a type, on the
  desktop and the phone.

### Modified Capabilities

- `ontology-management`: ontology storage in `ontology.ttl`, parsing on
  import, the move of old objects, `ontology_types` for every ontology.
- `uuid-object-storage`: ontologies no longer have a `page.md`.
- `semantic-graph-index`: an object's `ontology.ttl` is part of its graph.

## Impact

- Core: `ontology.rs`, `object.rs` (import), `vault.rs` (bundled ontologies),
  `vault_import/write.rs`, `semantic/graph.rs` and `fingerprints.rs` (a fourth
  indexed file; the fingerprint table format changes, so the next open
  re-checks every object once).
- Desktop: new `ontology_read`, `ontology_usage`, `ontology_add_type`
  commands; on-open move in `src-tauri`, `cerboid` and the CLI.
- Frontend: `viewers/ontology/`, `object-kinds/ontology/`.
- Agent guide (`cli/src/guide/ontology.md`) and man page where they describe
  where types live.
- Existing vaults: Schema.org and FOAF objects of each vault become parsed
  vocabularies on the first open with this build.
