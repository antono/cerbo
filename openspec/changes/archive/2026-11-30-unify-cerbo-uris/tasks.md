# Tasks

## 1. Vault identity

- [x] 1.1 Add `core/src/vault_identity.rs`: read/write `.cerbo/vault.toml` (`id`) atomically; `vault_init` writes it for a new `.cerbo/` and leaves an existing one alone; verify unit tests for create, idempotent init, malformed file error
- [x] 1.2 `vault_add` and `auto_vault_register` take the id from `vault.toml`; a missing file gets the existing registry id when the folder is already registered, otherwise a fresh one; registering a second folder with an already-registered id fails and names both folders; verify unit tests for each `vault-identity` scenario
- [x] 1.3 Backfill `vault.toml` for registered vaults that lack it when they are listed or opened, using the registry id; verify a unit test
- [x] 1.4 Update the man page (FILES, `init`, `vault add`) and the `vault-management` wording; verify `nix build .#cerbo`

## 2. URI core

- [x] 2.1 Add `core/src/uri.rs` with `CerboUri` (parse/print `cerbo://<vault>/<obj>`, `cerbo:///<obj>`, `#term`, `system`), resolve against a vault id, relativise for a vault; replace `NS_OBJECTS`/`NS_GRAPHS`/`NS_CERBO` in `rdf.rs`; verify unit tests including rejection of `cerbo://<uuid>` and `cerbo://objects/<uuid>`
- [x] 2.2 `links.rs`: extract only new-form object links; `page_write` normalises own-vault absolute links to `cerbo:///`; verify tests for normalising, keeping foreign links and ignoring old forms
- [x] 2.3 `object.rs` / `ObjectMeta`: write `<cerbo:///uuid>` subjects, read relative and absolute; drop legacy readers (D6); verify meta round-trip tests

## 3. Graph and vocabulary

- [x] 3.1 Semantic index: resolve vault files against the vault id, name each object's graph by its IRI, similarity graph `cerbo://<vault>/graphs/similarity`, `cerbo:` → `cerbo://system/ontology/`; verify `semantic-graph-index` and `cerbo-uri-scheme` scenario tests
- [x] 3.2 `ontology.rs`: vault-owned namespace `cerbo:///<uuid>#`; prefix map stores the relative form and expands it per vault; verify the `ontology-management` scenario
- [x] 3.3 `vault_import`: write `cerbo:///` links and vocab namespaces; verify import tests on both fixtures

## 4. CLI and MCP

- [x] 4.1 MCP guide resources at `cerbo://system/guide/<topic>`; guide text (`usage.md`, `management.md`, `ontology.md`) describes the new grammar; verify `mcp_guide` tests
- [x] 4.2 Remove `vocabulary_migration`, `cerbo migrate vocabulary`, its automatic run in the CLI and the desktop launcher, and its man page section; verify `nix build .#cerbo .#cerbo-desktop`
- [x] 4.4 cerboid: agent context pages as `cerbo://<vault>/<uuid>` ACP resources; verify `build_prompt` tests
- [x] 4.3 Man page: describe the URI grammar (LINKS / FILES); verify the generated `cerbo.1` renders

## 5. Desktop

- [x] 5.1 Add `src/lib/cerbo-uri.ts`; use it in `wikilink-plugin`, `link-picker`, `attachment-drop`, `sparql-console`; editor inserts `cerbo:///<uuid>`; verify unit tests
- [x] 5.2 Click handler: `preventDefault` for every non-http(s) link, foreign-vault notice; current vault id available to the preview; verify unit tests for each `cerbo-link-resolution` scenario
- [x] 5.3 Update e2e specs and fixtures to the new forms; verify the desktop e2e suite

## 6. Wrap-up

- [x] 6.1 Update the remaining specs that quote old forms (`backlinks`, `graph-query`, `cli-man-page`, `wikilink-to-cerbo-link-insertion`, `desktop-sparql-console`) through this change's deltas or at archive
- [x] 6.2 `grep -rn 'cerbo://objects\|cerbo://ontology\|cerbo://graphs\|cerbo://vocab\|cerbo://guide'` finds nothing outside archived changes; full `cargo test`, `bun test`, `nix build .#cerbo .#cerbo-desktop`
