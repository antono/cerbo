# Proposal

## Why

Vaults end up wherever they were created: `~/Documents`, `~/Sync` (synced by Syncthing, which also copies `.git` and can corrupt it when two machines run git at once), temp folders. `cerbo vault clone` needs a path every time, and the desktop app has to ask for one. With git as the sync mechanism, a vault does not need to live in a folder the user picks: it needs one known, private place per machine.

## What Changes

- A standard vault storage folder: `$XDG_DATA_HOME/cerbo/vaults/` (`~/.local/share/cerbo/vaults/` on Linux, the platform data directory on macOS and Windows, the app's private storage on Android). Each vault is in `<storage>/<vault id>/`.
- The storage folder is the default, not a rule: `cerbo vault create NAME`, `cerbo vault clone URL` with no `PATH`, and the desktop's "New vault" and "Add vault from git" put the vault there. An explicit path still works (a vault that is a submodule of a code project stays there).
- `storage.toml` in Cerbo's config folder can set `vaults_dir` to another folder.
- A vault's name for people comes from the registry, never from its folder name: folders in storage are ids. The README block heading and the default clone name use the registry name (for clone: the repository name from the URL).
- `cerbo vault move VAULT [PATH]` moves a registered vault's folder (default: into storage under its id), with its git repository, and updates the registry. The desktop app offers the move once per vault that lives outside storage, except a vault inside another repository (submodule or nested).
- `cerbo vault path VAULT` prints a vault's folder, and the desktop app can reveal it in the file manager, since storage folders are hidden and named by id.

## Capabilities

### New Capabilities
- `vault-storage`: the storage folder, its override, where new and cloned vaults go, the name rule, moving a vault into storage, and the desktop move offer.

### Modified Capabilities
- None in `openspec/specs/`. `cerbo vault clone` (from `add-vault-git`, not archived) gets an optional `PATH`; its delta text in `add-vault-git` is updated in place to point here.

## Impact

- `core`: new storage module (folder resolution, override, move); registry; `guide` (README heading from the registry name); `git::clone` (clone into a staging folder in storage, then rename to the id).
- `cli`: `vault create`, `vault move`, `vault path`, `vault clone` with optional PATH; man page.
- `src-tauri` and frontend: New vault and clone dialogs default to storage; move offer; reveal folder.
- Android: storage under the app's data dir (already the XDG data home there).
