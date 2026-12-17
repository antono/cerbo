# Tasks: add-ontology-viewer

## 1. Vocabulary parsing and writing (core)

- [x] 1.1 `ontology::parse_vocabulary(bytes, url)`: format candidates from the URL extension, the content and the fallbacks; Oxigraph `RdfParser`; first non-empty parse wins; quads flattened; error names the first candidate's failure (Rust tests: Turtle, RDF/XML, JSON-LD, N-Triples, an HTML page refused, an empty file refused)
- [x] 1.2 `rdf::serialize_vocabulary(triples, prefixes)`: sorted triples, standard prefixes plus the ontology's own (test: same bytes for shuffled input)
- [x] 1.3 One import function: `object_import_ontology` and `ontology::import` parse, write `meta.ttl` + `ontology.ttl`, no `page.md`, title from the vocabulary's `owl:Ontology` label when it has one; refused file creates nothing and registers no prefix (tests in `ontology.rs`/`object.rs`; `vault.rs` init test with a stubbed fetch where one exists)
- [x] 1.4 Vault-owned vocabularies: `create` writes an empty `ontology.ttl`, `add_type` reads and writes `ontology.ttl`, no `page.md` (update the existing `ontology.rs` tests)
- [x] 1.5 `vault_import::write`: declarations to `ontology.ttl`, no generated `page.md` (update `vault_import` tests)

## 2. Moving old ontologies (core + hosts)

- [x] 2.1 `ontology::migrate_storage(ctx) -> Vec<String>`: declarations out of `meta.ttl`, or a parsing `page.md`, into `ontology.ttl`; `page.md` removed after `ontology.ttl` is written; unreadable ones left with a warning (Rust tests for the three cases and for a second run doing nothing)
- [x] 2.2 Call it on open next to `move_flat_tree_file` in `src-tauri/src/lib.rs`, `cerboid/src/registry.rs` and `cli/src/main.rs`; warnings logged (build + existing tests pass)

## 3. Index and reading (core)

- [x] 3.1 `ObjectGraph::read` parses `ontology.ttl`; `INDEXED_FILES` gets it, fingerprint header `CFP2` (test: vocabulary queryable; edited behind Cerbo's back is seen)
- [x] 3.2 `ontology::read(ctx, uuid) -> OntologyData` per design D6, with compact names and external IRIs; `ontology::types` built on it (tests: hierarchy, labels by language, OWL classes, `domainIncludes`, external parent, imported FOAF-like vocabulary listed)
- [x] 3.3 Usage query in core: `(type, page)` pairs from the index mapped back to file IRIs (test with an annotated page and a vault-owned type)
- [x] 3.4 Agent guide `cli/src/guide/ontology.md` and `cli/man/cerbo.md`: where types live, imports parse RDF and refuse other files (guide tests pass)

## 4. Desktop commands

- [x] 4.1 `src-tauri/src/ontology.rs`: `ontology_read`, `ontology_usage` (under the index gate), `ontology_add_type`; registered in `lib.rs` (`cargo check`, build)

## 5. Viewer (frontend)

- [x] 5.1 Add `cytoscape` as a direct dependency (`bun add`), regenerate `nix/bun.nix`
- [x] 5.2 `viewers/ontology/ontology.ts`: types, tree building (roots, external groups, multi-parent, sort, search keeping ancestors), card data, schema elements and neighbourhood scope (vitest)
- [x] 5.3 `object-kinds/ontology/kind.ts`: icon, in tree, right panels Links/Agent/History, no create (registry tests)
- [x] 5.4 `viewers/ontology/viewer.ts` + `OntologyViewer.svelte`: header, Tree/Schema switch, tree with counts, properties list, card, shared selection, empty/warning state (`bun run check`)
- [x] 5.5 `SchemaView.svelte`: Cytoscape, breadthfirst layout, dimmed external nodes, labelled property edges, scope toggle past 150 classes, tap selects, theme colours from CSS variables
- [x] 5.6 Add type dialog for vault-owned vocabularies (shadcn components, `OptionSelect` for the parent)
- [x] 5.7 Phone layout: card full-screen with Back in Tree, sheet in Schema

## 6. End-to-end

- [x] 6.1 e2e `e2e/specs/vault/ontology-viewer.e2e.ts` (desktop): open a vault-owned vocabulary and an imported fixture, tree hierarchy, search, card with a page that uses the class and opening it, Schema view shows nodes and keeps the selection, Add type, imported has no Add type, right panel tabs
- [x] 6.2 Same file, phone: card full-screen and Back, view switch and Add type on screen, Add type dialog enlarged still reachable, schema sheet on screen
- [x] 6.3 Existing e2e touching ontologies (`object-tree`, search) still pass; `bun run check`, vitest, `cargo test` for core, cli, src-tauri

## Workflow follow-up

- Sync specs and archive the change after review.
- Deploy to beast through the-flake when asked.
