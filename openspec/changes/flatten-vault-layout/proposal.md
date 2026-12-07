# Proposal

## Why

A vault is now one git repository that holds only vault data (see `add-vault-git`). Hiding that data under `.cerbo/` no longer helps anyone:
- a forge shows a repository with a lone hidden folder;
- `rg` and `fd` skip it by default;
- people take a dot folder for cache, not for their notes.

Putting the data at the vault root, with a guide for people and one for agents, makes a vault readable everywhere.

## What Changes

- **BREAKING** New vault layout at the vault root:
  - `cerbo.toml`: vault id plus the `[prefixes]` that were in `ontology-map.toml`;
  - `vault/<uuid>/`: objects, formerly `.cerbo/objects/`;
  - `trash/`: now committed and synced, formerly ignored `.cerbo/trash/`;
  - `README.md` and `AGENTS.md`;
  - `.gitignore`, which keeps ignoring the `cerbo/` symlink tree.
- A vault is found by its `cerbo.toml`, not by a `.cerbo/` folder.
- `README.md` and `AGENTS.md` each hold one Cerbo block between `<!-- cerbo:begin -->` and `<!-- cerbo:end -->`. Cerbo keeps the block current and never touches text outside it. The README block is a page index for people, and the AGENTS block tells agents the layout and how to change the vault.
- `cerbo migrate` converts old vaults. It is explicit, resumable, and refuses to overwrite.
- The desktop app offers migration when it finds the old layout. If the vault has no git repository yet, it first offers to create one and commit the current state, then commits the migration.
- Nothing except `cerbo migrate` reads the old layout.

## Capabilities

### New Capabilities

- `vault-guide-files`: `README.md` and `AGENTS.md` with Cerbo-owned blocks.
- `vault-layout-migration`: the `cerbo migrate` command and the desktop migration flow with an optional safety commit.

### Modified Capabilities

- `vault-management`, `vault-init`, `vault-identity`, `vault-cwd-auto-discovery`, `vault-auto-registration`, `vault-symlink`: vault marker, init output and discovery use `cerbo.toml` and the flat layout; `trash/` is no longer git-ignored.
- `uuid-object-storage`, `page-crud`, `page-attachments`, `object-trash`, `ontology-management`, `page-metadata-index`, `backlinks`, `slug-resolution`, `wikilink-editing`, `cerbo-uri-scheme`: paths move from `.cerbo/objects/` to `vault/`, from `.cerbo/trash/` to `trash/`, and the prefix map moves into `cerbo.toml`.
- `cli-man-page`: the STORAGE section describes the flat layout.

## Non-goals

- Reading both layouts. Old vaults must be migrated.
- Changing object folder contents (`page.md`, `meta.ttl`, `annotations.ttl`, attachments).
- Making `README.md` or `AGENTS.md` vault pages.
- Moving vaults out of code projects automatically. Cerbo only recommends it.

## Impact

- `core`: vault context paths, discovery, init, trash, symlink tree, prefix map, metadata index, the guide-file writer, and a new migration module.
- cerboid and host access: the protected vault paths become `cerbo.toml`, `vault/` and `trash/` instead of `.cerbo/`.
- Desktop: the migration dialog, and the frontend helpers that build object paths.
- e2e fixtures and `test-vault/` move to the new layout.
- `add-vault-git` builds on this layout: the repository root is the vault root, and the migration safety commit uses its commit code.
- `cli/man/cerbo.md`: new `migrate` command and the STORAGE section.
