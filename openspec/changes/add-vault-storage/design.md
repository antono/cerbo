# Design

## Context

The registry (`vaults.toml`, `vaults.auto.toml` in the config folder) maps vault ids to folders. `cerbo init` makes a vault in the current folder; `cerbo vault add NAME PATH` registers one; `cerbo vault clone URL PATH` (add-vault-git) clones and registers. On Android, `src-tauri/src/android.rs` points `XDG_DATA_HOME` at the app's private storage. The README block heading is the vault folder's name the first time it is written.

## Goals / Non-Goals

**Goals:**
- One place per machine where Cerbo puts vaults unless told otherwise.
- Moving a vault never loses data, even when interrupted.

**Non-Goals:**
- Forcing every vault into storage.
- Moving vaults that are part of another repository.

## Decisions

### D1. Storage folder

`storage_dir()` = `vaults_dir` from `<config_dir>/storage.toml` when set (a `~` prefix expands to the home folder), else `<data_dir>/cerbo/vaults`, where `<data_dir>` is `$XDG_DATA_HOME` or `~/.local/share` on Linux, the `dirs::data_dir()` equivalent on macOS and Windows, and the app data dir on Android (already `XDG_DATA_HOME` there). The folder is created on first use.

Alternative: `~/Documents/Cerbo`. Rejected by the user: vault folders are synced by git and read through Cerbo or a forge, so a hidden app-data folder is fine and keeps Documents clean.

### D2. Folder name is the id

`<storage>/<vault id>/`. The id never changes, so the folder never needs renaming and two vaults with one name never collide. The id is known for `vault create`. For a clone it is known only after the clone: Cerbo clones into `<storage>/.clone-<random>/`, reads `cerbo.toml`, checks the id is not registered, then renames the folder to `<storage>/<id>/` (same filesystem, one rename). On any failure the staging folder is removed. An empty repository gets a new id, as today.

### D3. Names for people

The registry name is the vault's name. Defaults: `vault create NAME` takes it; `clone` without `--name` takes the last path segment of the URL without `.git`; `vault add` keeps its NAME. The README block heading, when first written, is the registry name (falling back to the folder name only for a vault not yet registered, as with `cerbo init` in a folder of the user's choice).

### D4. Move

`cerbo vault move VAULT [PATH]` (default `PATH`: `<storage>/<id>`):
1. Refuse when the vault is inside another repository (submodule or nested), when `PATH` exists and is not empty, when a sync is in progress (`cerbo-sync.toml`), or when cerboid serves the vault with an agent session or pending approval (ask it; if cerboid runs, it closes the vault first).
2. Same filesystem: one `rename(2)`. Otherwise copy into `PATH.cerbo-move/`, fsync, rename to `PATH`, update the registry, then delete the source. A progress file in the config folder (`move.toml`: id, from, to, state) lets a rerun finish or roll back.
3. Update the registry entry (manual or auto) and the active vault path. The git repository moves with the folder; a git dir outside the folder (submodule) never applies, because step 1 refuses those.

### D5. Desktop offer

When the desktop opens a vault outside storage that is not inside another repository, it shows a one-time bar "Move this vault to Cerbo's storage?" with Move / Not now / Never. "Never" is remembered per vault id in `ui.toml`; "Not now" asks again next launch. Move runs D4. At launch, and after a failed Move, the desktop also reads `move.toml`: a move cut short (for example after the rename and before the registry update, when the registry still names the missing old folder and the vault can neither open nor be offered the move) shows a bar with "Finish move", which reruns D4 for that vault and so finishes it.

### D6. Reveal

`cerbo vault path VAULT` prints the folder. The desktop vault menu gets "Show folder" (opens the file manager) and the About dialog shows the storage folder (the app has no settings view; About already lists the vault's folder and versions).

## Risks / Trade-offs

- [Hidden folder named by id is hard to find by hand] → `vault path`, "Show folder", the symlink tree `cerbo/` inside the vault, and the README.
- [Move across filesystems is slow for large vaults] → progress shown; resumable.
