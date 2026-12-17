# Design: Ontology viewer and ontology storage as data

## Context

An Ontology object (`schema:DefinedTermSet`) comes from four places:

| Source | Code | Writes today |
|---|---|---|
| `cerbo init` (Schema.org, FOAF) | `vault.rs` → `object::object_import_ontology` | downloaded text → `page.md` |
| `cerbo import-ontology` | `object::object_import_ontology` | downloaded text → `page.md` |
| MCP `ontology_import` | `ontology::import` | downloaded text → `page.md` |
| MCP `ontology_create` / `ontology_add_type` | `ontology::create`, `add_type` | `rdfs:Class` in `meta.ttl`, generated `page.md` |
| `cerbo import-vault` | `vault_import::write` | `rdfs:Class`/`rdf:Property` in `meta.ttl`, generated `page.md` |

So the vocabulary is either unparsed text or mixed into the object's own
metadata, and the app opens it as a Markdown page. Ontology tools such as
Protégé and WebProtégé show a class hierarchy as an indented tree with a
detail pane; WebVOWL and OntoGraf draw node-link diagrams; LODE, pyLODE and
Widoco generate reference pages. Usability studies (Fu, Noy, Storey 2013 and
the eye-tracking follow-up) found the tree better for finding a class and the
graph better for understanding how classes relate, so the viewer offers both.

## Goals / Non-Goals

**Goals:** one storage shape for every ontology; imported files parsed once,
at import; vocabularies in the semantic index; a viewer with a Tree view and
a Schema view, on the desktop and the phone; usage of each class in the
vault; adding a type to a vault-owned vocabulary from the viewer.

**Non-Goals:** editing imported vocabularies; OWL reasoning (inferred
classes); bundling Schema.org into the binary; showing OWL restrictions and
other blank-node axioms beyond keeping them in the file.

## Decisions

### D1. `ontology.ttl` holds the vocabulary

An Ontology object is `meta.ttl` (object class, title, dates,
`schema:url` of an import, `cerbo:vaultOwned`, `cerbo:importFormat`) plus
`ontology.ttl`, the vocabulary as Turtle. It has no `page.md`. Turtle, not
TOML: the content is RDF, Turtle is its standard text form, diffs line by
line in git, and the vault's `.ttl` merge driver already handles it.

### D2. Import parses with Oxigraph, trying formats in order

`ontology::parse_vocabulary(bytes, url) -> Vec<Triple>` builds a candidate
list: the format named by the URL's extension (`.ttl`, `.nt`, `.nq`, `.trig`,
`.rdf`/`.owl`/`.xml`, `.jsonld`/`.json`), then one sniffed from the content
(`<` after whitespace → RDF/XML, `{` or `[` → JSON-LD, otherwise Turtle),
then Turtle, RDF/XML and JSON-LD. The first that parses with at least one
triple wins. Quads lose their graph name. If none parses, the import fails
with the first candidate's error and creates nothing: an HTML page or a 404
body is never stored as a vocabulary. All imports (`object_import_ontology`,
`ontology::import`) share one function; `object_import_ontology` is kept as
the CLI's entry point and calls it.

### D3. Writing is deterministic

`ontology.ttl` is written by `rdf::serialize_vocabulary(triples, prefixes)`:
triples sorted (subject, predicate, object; named nodes before blank nodes),
with the prefixes `rdf`, `rdfs`, `owl`, `xsd`, `schema` and the prefix the
ontology is registered under. Re-importing the same file gives the same
bytes apart from blank-node labels.

### D4. Old objects are moved on open

`ontology::migrate_storage(ctx) -> Vec<String>` (warnings) runs where
`move_flat_tree_file` runs: desktop `vault_open`, cerboid's registry and the
CLI's vault resolution. For each Ontology object without `ontology.ttl`:

- `meta.ttl` has triples whose subject is not the object → those go to
  `ontology.ttl`, `meta.ttl` keeps the rest; a generated `page.md` is removed
  (for a vault-owned or vault-import ontology it only repeated the list).
- otherwise a `page.md` that parses (D2, URL from `schema:url`) → its
  triples go to `ontology.ttl` and the `page.md` is removed;
- otherwise (no declarations and a `page.md` that is not RDF) → nothing
  changes, and a warning names the object. The viewer shows it as empty with
  the warning text.

Files are written atomically, `ontology.ttl` before anything is removed, so a
crash leaves the old shape or both (the next open finishes).

### D5. The index reads `ontology.ttl`

`ObjectGraph::read` adds `ontology.ttl` to the files it parses, and the
fingerprint table stamps it too: `INDEXED_FILES` has four entries and the
table header becomes `CFP2`, so an index of the old format re-checks every
object once. Vocabulary IRIs in `cerbo:///` form are made absolute like any
other.

### D6. Reading a vocabulary for the viewer

`ontology::read(ctx, uuid) -> OntologyData`:

- **Classes**: named subjects typed `rdfs:Class` or `owl:Class`.
- **Properties**: named subjects typed `rdf:Property`, `owl:ObjectProperty`,
  `owl:DatatypeProperty` or `owl:AnnotationProperty`.
- **Label**: `rdfs:label`, then `skos:prefLabel`, preferring a literal with
  no language, then `en`, then any. **Comment**: `rdfs:comment`, then
  `skos:definition`, same preference.
- **Parents**: named objects of `rdfs:subClassOf` / `rdfs:subPropertyOf`.
- **Domain / range**: `rdfs:domain`/`rdfs:range` and
  `schema:domainIncludes`/`schema:rangeIncludes`, named nodes only.
- **External**: IRIs used as parent, domain or range that this vocabulary
  does not declare (e.g. `schema:CreativeWork` as a parent in a vault
  vocabulary), with a compact name.
- Every IRI gets `name`: compacted with the vault's prefix map and the
  built-in prefixes (`schema:Place`), or the local name after `#`/`/`.
- Plus the object's title, `schema:url`, prefix and namespace from the map,
  `vaultOwned`, a description (`owl:Ontology`'s `dcterms:description`,
  `rdfs:comment` or `dc:description`), and a warning when D4 left the object
  unmoved.

`ontology::types` (MCP `ontology_types`) reads the same data, so imported
ontologies stop returning an empty list.

### D7. Usage comes from the index

The desktop command `ontology_usage(uuid)` runs one SPARQL query over the
vault: `SELECT DISTINCT ?t ?p { GRAPH ?g { ?p schema:mentions ?m . ?m a ?t } }`,
keeps rows whose type is one of the vocabulary's classes (compared in
absolute form, returned in the file's form) and returns
`{ iri: [pageUuid…] }`. It runs after the vocabulary is shown, so a slow
index never delays the viewer. Counts in the tree are direct (not rolled up
from subclasses).

### D8. The viewer

`viewers/ontology/` matches `objectType === 'Ontology'`. A header with the
title, a view switch **Tree | Schema** and, for a vault-owned vocabulary,
**Add type**.

- **Tree**: a search field and the class hierarchy as an indented tree:
  roots are classes with no declared parent in this vocabulary (an external
  parent is shown as a dimmed root group), children sorted by name, expand /
  collapse, a class with several parents appears under each. A usage count
  badge per class. A second section lists properties. Selecting an item
  shows its card: label, name, IRI (copy), comment, parents and subclasses
  (links that select), properties whose domain is the class (with ranges),
  for a property its domain and range, and the vault's pages annotated with
  the class (links that open them).
- **Schema**: Cytoscape (MIT; already in the bundle through Mermaid, now a
  direct dependency, loaded only by this viewer). Nodes are classes
  (external ones dimmed), edges are subclass links (hollow arrow to the
  parent) and object properties from domain to range (labelled). Layout:
  `breadthfirst` with parents on top. Scope: the whole vocabulary when it has
  at most 150 classes, otherwise the selected class's neighbourhood (parents,
  children, property neighbours; two steps), with a toggle. Pan, zoom and
  pinch come from Cytoscape; tapping a node selects it and shows the same
  card in a side pane (desktop) or a bottom sheet (phone).
- The selection is shared by both views, so switching views keeps context.
- **Phone**: the tree fills the screen; selecting opens the card full-screen
  with Back. Schema fills the screen with the card as a sheet.

### D9. Object kind

`object-kinds/ontology/kind.ts`: `objectType: 'Ontology'`, icon `BookA`,
`inTree: true`, no `create` (ontologies are imported or created by agents),
`rightPanels: ['links', 'agent', 'history']`.

### D10. Adding a type

A dialog (name, label, description, parent picked from the vocabulary's
classes) calls the desktop command `ontology_add_type(uuid, …)`, which
resolves the object's prefix and calls `ontology::add_type`. The viewer
reloads and selects the new class.

## Risks / Trade-offs

- **Bigger index**: Schema.org adds about 16 000 triples per vault. Queries
  that match any subject (`?s schema:name ?n`) are not affected, because
  Schema.org labels with `rdfs:label`; queries written against `rdfs:label`
  may now also see classes. Accepted: classes are real data in the vault.
- **Large vocabularies in the browser**: Schema.org has about 800 classes and
  1 500 properties; the tree is virtualised only by collapsing (roots start
  collapsed past 200 classes), and the schema switches to neighbourhood
  scope.
- **Old files kept**: a `page.md` that is not RDF stays; the user removes or
  re-imports it.
