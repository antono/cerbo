# Design

## Context

Today `cerbo init` makes a vault in the current folder, `cerbo vault create` and `cerbo vault clone` put vaults in `<storage>/<id>/` (`core/src/storage.rs` `vault_dir`), and any folder with `cerbo.toml` counts as a vault (walk-up in `core/src/vault.rs`). The user decided on 2026-12-21 that every vault folder is `<slug>.cerbo` and its repository `<slug>.cerbo.git`, strictly.

## Goals / Non-Goals

**Goals:** one naming rule for every vault folder; a plain `git clone …/x.cerbo.git` gives a valid vault; old folders get renamed without losing data.

**Non-Goals:** renaming forge repositories; changing what is inside a vault; using the folder name as identity.

## Decisions

### D1. One slug function in core
`core::vault_name::slug(name) -> Result<String>`: lowercase (Unicode `to_lowercase`), runs of non-alphanumeric characters → `-`, trimmed. Unicode letters are kept (`Мои заметки` → `мои-заметки.cerbo`), so names in any script work; no transliteration. Every caller (init, create, clone, rename, storage rename, desktop) uses it, plus `folder_name(slug) = slug + ".cerbo"` and `is_vault_folder(path)`.

*Alternative:* ASCII-only slug — rejected, it empties Cyrillic or Chinese names.

### D2. The suffix is checked where a vault root is accepted
The walk-up, `vault add`, auto-registration, registry load for opening and `cerboid` serving all go through one check, `vault_folder::require(path)`, which returns an error carrying the suggested path. `cerbo vault list`, `vault remove`, `vault path` and `vault move` still work on such a vault, so the user can fix it. `cerbo migrate` keeps working on old-layout folders and ends by printing the rename command.

### D3. Free name in storage
`storage::free_folder(storage, slug)` returns `<slug>.cerbo` or the first free `<slug>-N.cerbo` (N from 2). Outside storage a taken name is an error, never a `-N` suffix: the user chose that folder.

### D4. Storage rename pass
On start (CLI context creation, `cerboid` start, desktop start) a pass renames each registered vault whose folder is a direct child of storage and is a UUID to `free_folder(slug(registry name))`. It reuses the resumable move in `vault_move.rs` (same filesystem, so a single `rename`) and its `move.toml` record. Every move holds `move.lock` (`flock`) while it runs; the pass only tries it, so a second process starting at the same time skips the pass, and a pass finds nothing to do while a `move.toml` is left unfinished. The daemon closes the vault before the rename, as for `vault move`.

### D5. Clone folder name
`clone_folder_name(url)`: last path segment, strip `.git`, strip `.cerbo`, slug it, add `.cerbo`. A warning is printed (and returned in JSON as `"warning"`) when the URL did not end in `.cerbo.git`/`.cerbo`.

### D6. `cerbo init NAME`
`init` gets an optional positional `NAME`. With it: refuse when cwd is inside a vault, create `./<slug>.cerbo/`, run the existing init there with the README heading set to `NAME`. It does not register the vault: auto-registration takes care of it on first use, as today for `cerbo init`. Without it: today's top-up inside a vault, otherwise an error.

### D7. `cerbo vault rename`
New subcommand: change the registry name, rewrite the README block heading (already the source of the name in clones), then move the folder to `<parent>/<new slug>.cerbo` with the move machinery when the slug differs. Desktop: Rename in Vault info (and Rename folder in the required-rename dialog) calls the same core function directly from the desktop backend, which first asks `cerboid` to close the vault, as the desktop's `vault move` already does; `cerboid` needs no new call.

### D8. Desktop
The "move to storage" offer (Move / Not now / Never) is removed, and so is the stored Never flag. A registered vault without the suffix gets the required Rename folder dialog (Rename folder / Cancel). New vault and Clone dialogs show the resulting folder name live as the name or URL is typed.

### D9. Vaults inside another repository are exempt
The user decided (2026-12-21) that a vault that is a submodule, a repository nested in another, or a folder tracked by an outer repository keeps any folder name: `require_vault_folder` lets it through, and `vault rename` changes only its name and README heading. Detection reuses the outer-repository check of `vault move`. Cerbo never touches the outer repository.

*Alternatives:* refusing with instructions, or running `git mv` in the outer repository — rejected by the user.

## Risks / Trade-offs

- **Paths kept outside Cerbo break** (shell aliases, editor projects, Syncthing folders pointing at `<storage>/<id>`). → The rename prints old → new; the man page notes it.
- **Strict refusal surprises users with hand-made vaults.** → The error gives the exact command to fix it.
- **Vaults inside code repositories** keep unsuffixed names (D9), so the convention is not universal. → Only folders Cerbo can rename on its own are held to it.

## Migration Plan

1. Ship the slug helper, the check and the storage rename pass together, so no released build refuses a storage vault it has not renamed.
2. Rename `test-vault/` to `test-vault.cerbo/` and update every reference.
3. Rollback: an older build reads `<slug>.cerbo` vaults fine (it only stored paths), so downgrade needs nothing.

## Open Questions

None. Resolved 2026-12-21: vaults inside another git repository are exempt from the suffix rule (D9).
