# Design: Unify Cerbo URIs

## Context

Object links exist in two forms (`cerbo://<uuid>`, `cerbo://objects/<uuid>`).
Different layers accept different subsets, and the desktop preview lets an
unrecognised link navigate the webview ("The URL can't be shown"). System
namespaces put words in the URI authority. The vault id is local to each
machine's registry (`core/src/vault.rs` `vault_add`, `auto_vault_register`).
The user re-imports vaults, so no compatibility with the old forms is needed.

## Goals / Non-Goals

**Goals**

- One grammar where the authority names whoever mints the names below it: a
  vault or Cerbo itself.
- A vault id that travels with the vault (git sync, another machine).
- Vault files that never contain their own vault's id, so a copied vault stays
  consistent.
- No `cerbo:` link can navigate the desktop webview.

**Non-Goals**

- Opening a page in another vault from a link.
- Reading or migrating the old forms.
- Changing import placeholder ids (`cerbo://n-…`, `cerbo://f-…`), which are
  replaced before anything is written.

## Decisions

### D1. Vault identity file

`.cerbo/vault.toml`:

```toml
id = "b2c3bff2-312f-4636-b26b-ff2d8352b55c"
```

- `vault_init` writes it with a fresh v4 UUID.
- `vault_add` and `auto_vault_register` read it and use it as the registry id.
  A folder with `.cerbo/` but no `vault.toml` gets one written. If the folder
  is already registered, the existing registry id is adopted, which keeps its
  cache directory and UI state; otherwise a fresh id is minted.
- Registering a second folder whose `vault.toml` carries an id that is already
  registered is refused. The error names both paths.
- The file is committed with the vault (not git-ignored), so the Android git
  clone sees the same id.

TOML matches the existing `.cerbo/tree.toml`. The file stays out of the RDF
graph: it is configuration, not knowledge.

### D2. Grammar

```
cerbo-uri   = "cerbo://" authority "/" path
authority   = vault-uuid / "system" / ""          ; "" = current vault
object      = "cerbo://" [vault-uuid] "/" object-uuid
vocab-term  = object "#" term
similarity  = "cerbo://" vault-uuid "/graphs/similarity"
system      = "cerbo://system/ontology/" name
            / "cerbo://system/guide/" topic
```

```
cerbo://b2c3…c4f8/97f8…e92b          object, absolute (graph, API, SPARQL)
cerbo:///97f8…e92b                   object, this vault (vault files only)
cerbo:///5a1c…0e3f#Recipe            vault-owned term, on disk
cerbo://b2c3…c4f8/graphs/similarity  derived graph
cerbo://system/ontology/slug         Cerbo vocabulary
cerbo://system/guide/usage           MCP guide resource
```

A UUID is a valid RFC 3986 `reg-name` (unreserved characters, 36 < 63). An
empty authority is allowed when "the URI scheme defines a default for host"
(RFC 3986 §3.2.2), which is how `file:///` means "this machine" (RFC 8089
§2). Here the default is the vault that holds the file. Vault-owned terms use
a hash namespace, the usual choice for small vocabularies. That keeps
`cerbo://<vault>/<object>/…` free for later use.

In the vault authority, a path segment that is a UUID is an object, and the
word `graphs` is reserved.

Sources: [RFC 3986 §3.2.2](https://www.rfc-editor.org/rfc/rfc3986#section-3.2.2),
[RFC 3986 §3.3](https://www.rfc-editor.org/rfc/rfc3986#section-3.3),
[RFC 8089 §2](https://www.rfc-editor.org/rfc/rfc8089#section-2),
[W3C Best Practice Recipes for Publishing RDF Vocabularies](https://www.w3.org/TR/swbp-vocab-pub/).
No Perplexity tool was available in this session. The decisions rest on the
RFC text above.

### D3. Two forms, one boundary

```mermaid
flowchart LR
  F["vault files<br/>cerbo:///obj"] -- "read: fill in vault id" --> G["graph / API<br/>cerbo://vault/obj"]
  G -- "write: strip own vault id" --> F
  A["agent / user input<br/>either form"] -- "normalise on save" --> F
```

```
 vault files (cerbo:///obj) --read--> graph, MCP, CLI (cerbo://V/obj)
            ^                                    |
            +------ write: cerbo://V/ -> cerbo:/// ---+
```

A `CerboUri` type in `core/src/uri.rs` parses and prints both forms. Reading
resolves an empty authority against the vault being read. Writing a vault file
turns the vault's own absolute IRIs into the empty-authority form. Absolute
IRIs of other vaults are kept as they are. This happens for `page.md` link
targets, `meta.ttl`/`annotations.ttl` IRIs, and prefix-map namespaces.

### D4. Graph names

Each object's named graph is the object's own absolute IRI (replacing
`cerbo://graphs/<uuid>`). The similarity graph is
`cerbo://<vault>/graphs/similarity`. The `cerbo:` SPARQL prefix is bound to
`cerbo://system/ontology/`.

### D5. Desktop preview

`wikilink-plugin` marks `cerbo:///<uuid>` and `cerbo://<current-vault>/<uuid>`
as object links. A `cerbo://<other-vault>/<uuid>` link gets
`data-cerbo-foreign`, and a click shows a notice. The click handler calls
`preventDefault` on every link that is not `http(s)`, before branching. The
frontend parser lives in one module (`src/lib/cerbo-uri.ts`), used by
`wikilink-plugin`, `link-picker`, `attachment-drop` and `sparql-console`.
Editor insertions write `cerbo:///<uuid>`.

### D6. Removing legacy readers

The following are deleted: `LEGACY_NS_SCHEMA` and the legacy term maps in
`rdf.rs`, the legacy branches in `ObjectMeta` parsing, `vocabulary_migration`,
`cerbo migrate vocabulary` with its man page section, and the
`vocabulary-migration` spec.

## Risks / Trade-offs

- **Existing vaults stop resolving links** → accepted: the user re-imports.
  Import writes the new forms.
- **Copy-pasting a page into another vault** → `cerbo:///` links then point at
  the new vault, where the targets don't exist, so they show as broken. This is
  the same as copying a relative link between websites, and is acceptable.
- **Two registered copies of one vault** → refused at registration with a
  clear error. A user who wants a real fork can give it a new id by deleting
  `vault.toml`.
- **Larger diff across ~40 files** → done in ordered task groups, each green
  before the next.

## Migration Plan

None. Re-import vaults with `cerbo import-vault`.

## Open Questions

None.
