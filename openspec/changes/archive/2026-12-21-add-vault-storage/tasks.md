# Tasks

## 1. Core

- [x] 1.1 Storage module: `storage_dir()` (D1) with `storage.toml` override and `~` expansion, created on first use; tests with temp XDG dirs and a broken `storage.toml`
- [x] 1.2 README block heading from the registry name (D3); `cerbo init` in a user folder keeps the folder-name fallback; tests
- [x] 1.3 `vault create NAME [--path]` in core: flat vault with new id in `<storage>/<id>`, registered; tests
- [x] 1.4 Clone without PATH (D2): staging folder in storage, checks, rename to id, name from URL; cleanup on every failure; duplicate id leaves nothing; tests with local bare repos
- [x] 1.5 Move (D4): refusals, same-fs rename, cross-fs copy with `move.toml` progress and resume, registry and active vault update, cerboid closes the vault first; tests incl. interruption at each state

## 2. CLI

- [x] 2.1 `cerbo vault create`, `cerbo vault clone URL [PATH]`, `cerbo vault move`, `cerbo vault path`; `--json`; man page; update the `add-vault-git` delta text for clone's optional PATH; CLI tests

## 3. Desktop

- [x] 3.1 New vault and Add vault from git default to storage (path field optional, shows the storage folder)
- [x] 3.2 Move offer bar (Move / Not now / Never, remembered in `ui.toml`), not for vaults inside another repository; a move cut short (`move.toml`) is offered "Finish move" at launch and after a failed Move (unit tests); e2e
- [x] 3.3 "Show folder" in the vault menu and the storage folder in the About dialog (no settings view exists); e2e for the visible parts

## 4. Verification

- [x] 4.1 `nix build .#cerbo .#cerbo-desktop .#cerboid`, `cargo test`, `bunx vitest run`, e2e green; `openspec validate add-vault-storage --strict`
