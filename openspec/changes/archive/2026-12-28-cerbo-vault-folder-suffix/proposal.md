# Proposal

## Why

A vault folder or repository does not show that it is a Cerbo vault: in storage it is a bare uuid, elsewhere any name, and `git clone` of a vault repository lands in a folder Cerbo knows nothing about. One fixed naming convention, `<name>.cerbo` for the folder and `<name>.cerbo.git` for its repository, makes a vault recognisable in a file manager, on a forge and in a shell, and makes a plain clone land in a valid vault folder.

## What Changes

- **BREAKING** Every vault folder SHALL be named `<slug>.cerbo`, where the slug is made from the vault's name (`My Notes` → `my-notes.cerbo`). A folder without the suffix is not opened, registered or served; commands name the folder it should be renamed to. Vaults inside another git repository (submodules, nested repositories) are exempt.
- **BREAKING** The vault storage holds `<storage>/<slug>.cerbo/` instead of `<storage>/<id>/`; a second vault with the same slug gets `<slug>-2.cerbo` (then `-3`, …). Existing id-named folders in storage are renamed automatically; vaults outside storage are renamed by the user (`cerbo vault move`, or the desktop's Rename folder).
- **BREAKING** `cerbo init NAME` creates a full vault in `./<slug>.cerbo/` in the current directory. `cerbo init` without `NAME` only tops up the vault it is run in, as today; in a folder that is not a vault it fails and asks for a name.
- `cerbo vault create NAME` still creates in storage, as `<storage>/<slug>.cerbo/`.
- `cerbo vault clone URL` without `PATH` takes the folder name from the URL: `…/braindump.cerbo.git` and `…/braindump.git` both become `braindump.cerbo`; the second prints a warning advising to rename the repository to `braindump.cerbo.git`. An explicit `PATH` must end in `.cerbo`.
- New `cerbo vault rename VAULT NAME` (and Rename in the desktop Vault info): changes the registry name and the README heading and always renames the folder to the new slug.
- The repository's own `test-vault/` becomes `test-vault.cerbo/`, with every reference to it.

## Non-goals

- No change of the vault layout inside the folder (`cerbo.toml`, `vault/`, `trash/`, guide files).
- Cerbo does not rename remote repositories on a forge; it only advises.
- The vault id stays the identity; the folder name is never used to identify a vault.
- No change of `cerbo migrate` from the old `.cerbo/` layout beyond telling the user to rename the folder afterwards.

## Capabilities

### New Capabilities
- `vault-folder-name`: the `<slug>.cerbo` / `<slug>.cerbo.git` convention, the slug rule, refusing folders without the suffix, renaming a vault together with its folder, and the folder name of a clone.

### Modified Capabilities
- `vault-init`: `cerbo init NAME` creates `./<slug>.cerbo/`; without a name it only tops up an existing vault.
- `vault-storage`: folders in storage are `<slug>.cerbo` instead of the id; id-named folders are renamed; the desktop move offer becomes a required rename for folders without the suffix.

## Impact

- `core`: `storage.rs` (`vault_dir`), `vault.rs` (registration, walk-up discovery, auto-registration), `vault_move.rs`, `git/clone.rs`, a new slug helper and a storage rename pass.
- `cli`: `init` takes `NAME`; `vault create`, `vault clone`, `vault move`, new `vault rename`; man page `cli/man/cerbo.md` (init, vault, Vault Storage, examples).
- `cerboid`: refuses to serve a folder without the suffix; storage rename before serving.
- Desktop (`src-tauri`, Svelte): New vault / Clone dialogs, Rename folder dialog, Vault info Rename; e2e incl. phone size.
- Android: app storage folders are renamed like any storage.
- Fixtures and docs: `test-vault/` → `test-vault.cerbo/` in tests, e2e, `AGENTS.md`, README.
