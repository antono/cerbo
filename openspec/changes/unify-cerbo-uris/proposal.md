# Unify Cerbo URIs

## Why

Cerbo writes object links in two forms. The editor and the graph use
`cerbo://objects/<uuid>`. Import, the agent guide and `link_pages` use
`cerbo://<uuid>`. The backend reads both, but the desktop preview only knows
the first, so a click on a short link sends the webview to a URL it can't show.
The Braindump vault has 172 such links, all dead in the preview. The specs
disagree too: `uuid-object-storage` says `cerbo://<uuid>`,
`cerbo-link-resolution` says `cerbo://objects/<uuid>`.

Neither form follows URI semantics (RFC 3986). The authority is meant to name
whoever mints the names below it. `cerbo://<uuid>` puts the object there, and
`cerbo://objects/` puts the word `objects` there. The system namespaces
(`cerbo://ontology/`, `cerbo://graphs/`, `cerbo://vocab/`, `cerbo://guide/`)
do the same.

A vault has no identity of its own either. Its UUID is minted by the local
registry, so the same vault gets a different id on each machine (desktop vs.
the git-synced Android copy).

## What Changes

- **Vault identity lives in the vault.** `.cerbo/vault.toml` holds `id`.
  `cerbo init` writes it. Registration reads it, and the registry uses it as
  the vault id. A copy of the vault has the same id, so registering two folders
  with one id is refused.
- **One URI grammar.** The authority is either a vault UUID or `system`:
  - `cerbo://<vault>/<object>`: an object. This form is used in the graph,
    SPARQL results, the MCP and CLI output.
  - `cerbo:///<object>`: an object in the current vault (empty authority, as in
    `file:///`). This is the only form written into vault files (`page.md`,
    `meta.ttl`, `annotations.ttl`, the prefix map), so files never carry their
    own vault's id and a copied vault stays self-consistent.
  - `cerbo://<vault>/<ontology-object>#<Term>`: a term of a vault-owned
    vocabulary, written as `cerbo:///<ontology-object>#` on disk.
  - `cerbo://<vault>/graphs/similarity`: the derived similarity graph. Each
    object's named graph is the object's own IRI.
  - `cerbo://system/ontology/…`: Cerbo's own vocabulary (prefix `cerbo:`).
  - `cerbo://system/guide/<topic>`: MCP guide resources.
- **Writers normalise.** Saving a page rewrites `cerbo://<own-vault>/<obj>` to
  `cerbo:///<obj>`.
- **The preview renders and handles only the new forms.** A link to another
  vault is shown but not opened yet. No `cerbo:` link, and no other non-http
  link, ever navigates the webview.
- **BREAKING:** `cerbo://<uuid>`, `cerbo://objects/<uuid>`,
  `cerbo://ontology/`, `cerbo://graphs/`, `cerbo://vocab/` and `cerbo://guide/`
  are no longer read. The legacy `cerbo:type`/`cerbo:title` vocabulary readers
  and `cerbo migrate vocabulary` are removed. Existing vaults are re-imported.
- The agent guide, the man page and the specs describe the new grammar.

## Capabilities

### New Capabilities
- `cerbo-uri-scheme`: the grammar, the on-disk vs. absolute forms, and
  normalisation.
- `vault-identity`: `.cerbo/vault.toml` and how registration uses it.

### Modified Capabilities
- `uuid-object-storage`: link format and the `meta.ttl` subject.
- `cerbo-link-resolution`: rendering and click handling.
- `semantic-graph-index`: object IRIs and graph names.
- `ontology-management`: vault-owned vocabulary namespace.
- `vault-init`: writes `vault.toml`.
- `vocabulary-migration`: removed.

## Non-goals

- Opening links to other vaults (they render, but a click only says so).
- Migrating existing vaults: the user re-imports them.
- Changing the import placeholder ids (`cerbo://n-…`, `cerbo://f-…`), which
  never reach disk.

## Impact

`core` (vault, rdf, object, links, semantic, ontology, vault_import, page),
`cli` (MCP guide, `main.rs`, man page), the desktop frontend
(`wikilink-plugin`, `link-picker`, `attachment-drop`, `sparql-console`), unit
and e2e tests, and the specs listed above.
