## 0. Prerequisites

- [x] 0.1 Archive `add-vault-storage` (all tasks done) so `openspec/specs/vault-storage/` exists for this change's delta
- [x] 0.2 Get the user's decision on the open question about submodule and nested vaults (design.md) and update the specs

## 1. Core naming

- [x] 1.1 Add `core` slug helper: `slug`, `folder_name`, `has_suffix`, with unit tests (spaces, Cyrillic, `!!!`, trailing `.cerbo`)
- [x] 1.2 Add `storage::free_folder` with the `-N` rule; change `vault_dir` callers to it
- [x] 1.3 Add `vault_folder::require` (exempting vaults inside another git repository, reusing the outer-repository check of `vault move`) and use it in walk-up discovery, `vault add`, auto-registration and opening; keep `vault list/remove/path/move` working on unsuffixed folders

## 2. Storage rename pass

- [x] 2.1 Rename id-named storage folders to `<slug>.cerbo` on start, through the resumable move and its lock
- [x] 2.2 Run the pass in CLI start, `cerboid` start (closing vaults first) and desktop start; tests for an interrupted pass and two processes

## 3. CLI

- [x] 3.1 `cerbo init [NAME]`: create `./<slug>.cerbo/`; no name → top-up inside a vault, else error
- [x] 3.2 `cerbo vault create`: storage folder `<slug>.cerbo`, `--path` must end in `.cerbo`
- [x] 3.3 `cerbo vault clone`: folder name from URL, warning for URLs without `.cerbo.git`, explicit `PATH` must end in `.cerbo`; `"warning"` in JSON
- [x] 3.4 `cerbo vault move`: default `<storage>/<slug>.cerbo`, accept an unregistered unsuffixed folder path
- [x] 3.5 New `cerbo vault rename VAULT NAME`: registry name, README heading, folder rename (name and heading only for a vault inside another repository)
- [x] 3.6 `cerbo migrate`: print the rename command when the folder lacks the suffix
- [x] 3.7 Update `cli/man/cerbo.md`: init, vault create/clone/move/rename, Vault Storage, examples, error texts

## 4. Daemon and desktop

- [x] 4.1 `cerboid` refuses to serve an unsuffixed folder with the suggested name (rename runs in the desktop backend, which closes the vault in `cerboid` first; design D7)
- [x] 4.2 Desktop: remove the move offer and its Never flag; add the required Rename folder dialog
- [x] 4.3 Desktop: Rename in Vault info; New vault and Clone dialogs show the resulting folder name
- [x] 4.4 e2e on desktop and phone size: rename dialog (incl. `enlarge()` + `expectReachable()`), Vault info rename, new vault and clone folder names

## 5. Fixtures and docs

- [x] 5.1 Rename `test-vault/` to `test-vault.cerbo/` and fix every reference (tests, e2e, `cli/tests/docs_fixtures.rs`, `AGENTS.md`, README, flake)
- [x] 5.2 Update guide text that names vault folders (README/AGENTS blocks, MCP guide, skills)

## 6. Checks

- [x] 6.1 `nix build .#cerbo .#cerbo-desktop`, cargo tests, e2e desktop + phone
- [x] 6.2 `openspec validate cerbo-vault-folder-suffix`
