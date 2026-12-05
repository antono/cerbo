# Tasks

## 1. Layout module

- [ ] 1.1 Add `core::layout` (config file, objects, trash, object dir, guide files, `detect` → Flat/Old/None); unit tests for each detection case
- [ ] 1.2 Remove `CerboContext::cerbo_dir()`, route every caller through `core::layout`; `cargo build` in devshell shows no remaining `.cerbo` joins (`rg '"\.cerbo"' core cli cerboid src-tauri` returns only migration code)
- [ ] 1.3 `cerbo.toml` reader/writer: id + `[prefixes.*]`, keep unknown keys, atomic write, clear error naming the file; tests

## 2. Discovery, init, identity

- [ ] 2.1 Walk-up finds `cerbo.toml`, reports Old for `.cerbo/vault.toml`; CLI and auto-registration show "needs `cerbo migrate`"; tests
- [ ] 2.2 `cerbo init` writes the flat layout and `.gitignore` with `/cerbo/` only; refuses on old layout pointing to `cerbo migrate`; tests
- [ ] 2.3 Registry and vault-identity rules on `cerbo.toml` (missing file written with registry id, copy refused); tests

## 3. Paths in features

- [ ] 3.1 Objects, pages, attachments, ontologies, metadata index and backlinks on `vault/`; existing tests pass on migrated fixtures
- [ ] 3.2 Trash on `trash/`, no longer git-ignored; trash tests updated
- [ ] 3.3 Symlink tree reads `vault/`, discovery via `cerbo.toml`; symlink tests pass
- [ ] 3.4 Host access protects `cerbo.toml`, `vault/`, `trash/` of other vaults; tests
- [ ] 3.5 Frontend gets object paths from the backend instead of building them (`cerbo-uri.ts`, `attachment-drop.ts`); unit tests

## 4. Guide files

- [ ] 4.1 Block parser/writer: replace between markers, append when missing, refuse on broken markers, user text byte-for-byte; tests incl. a file with CRLF line endings
- [ ] 4.2 README block from the metadata index (folders, relative links, 1000 cap with "N more"); updated on create/rename/move/trash/restore only and written only on change; tests incl. 1137 pages
- [ ] 4.3 AGENTS block template (layout, `cerbo:///` links, use CLI/MCP, commit trailer pointer); test that a vault created by init has it
- [ ] 4.4 Guide files excluded from objects, search and graph; test search miss

## 5. Migration

- [ ] 5.1 `cerbo migrate [PATH]`: pre-check targets, progress file, per-object rename, `cerbo.toml` from `vault.toml` + `ontology-map.toml`, `.gitignore` fix, guide files, remove `.cerbo/`, mark index stale; tests incl. 137 objects byte-identical
- [ ] 5.2 Resume after interruption at each state; test by killing between steps; "nothing to migrate" on flat vault
- [ ] 5.3 Every non-migrate command and the desktop app refuse old layout with a pointer to migration; tests
- [ ] 5.4 Desktop migration dialog (Migrate / Cancel, foreign-repo and extra-files warnings, move-to-own-folder advice); e2e on an old-layout fixture
- [ ] 5.5 After `add-vault-git` groups 1 and 4: "Create repository and migrate" + `cerbo migrate --git` with safety commit and migration commit (`Cerbo-Trigger: migrate`, renames detected); e2e

## 6. Docs and fixtures

- [ ] 6.1 Migrate `test-vault/` and e2e fixtures to the flat layout (run `git add -N` on new files before `nix build`)
- [ ] 6.2 `cli/man/cerbo.md`: `migrate` command, STORAGE section, init output; agent skill guides updated for `vault/` paths
- [ ] 6.3 `nix build .#cerbo .#cerbo-desktop`, `cargo test` in devshell, e2e green; `openspec validate flatten-vault-layout --strict`

## Workflow follow-up

- Implement before `add-vault-git` (except 5.5), then archive with `/opsx-archive`.
