# Parity: vaults

What the desktop app (Svelte + Tauri) does with vaults, and what `cerbruno`
has to do to match it. Written from the code, not from a run of either app.

**In short, for a non-technical reader.** Cerbo keeps notes in "vaults":
folders ending in `.cerbo`. The rules for creating, moving, cloning and
importing them already live in shared Rust code that `cerbruno` can call. What
is missing is the screens, plus some glue that today lives in the old app only.

| | Count |
|---|---|
| Requirements of the 15 vault specs + `vault-import-ui` | 97 |
| of these UI | 28 |
| of these SHARED | 45 |
| of these OUT | 24 |
| Neighbour requirements added here (all UI) | 6 |

Scopes: **UI** = build it in cerbruno. **SHARED** = core or cerboid does it;
cerbruno must call it and not break it. **OUT** = not for this port, with the
reason. In file references, `core/`, `cerboid/`, `src-tauri/` and `src/` are
from the repository root; "stores" is `src/lib/stores.svelte.ts`.

Differences between spec and old app are marked **GAP**.

---

## A. Opening a vault and what comes before it

Everything else ends here, so build it first.

### The open flow (used by every entry below)

Start (`src/routes/+layout.svelte` onMount): object types, UI settings, theme,
vault list, look for a move cut short, open the active vault, then a pending
`cerbo:` link.

Which vault is active (stores 659-681): `activeVaultId` of `state.toml`; if
that id is not registered, none; if none and there are vaults, the first one.

`openVault` (stores 683-756), in this order; the first check that hits shows
its dialog **instead of** the vault:

1. Save the open page (editor leave hooks). Busy text "Opening vault…".
2. Old layout? Migration dialog (vault-22).
3. Empty submodule? Fetch dialog (vault-101).
4. Folder without `.cerbo`? Rename dialog (vault-21).
5. Open: the `vault_open` steps below; then store it as active.
6. Load hidden tree types, pages, collapsed folders (dropping folders that no
   longer exist), active view, objects, prefix map.
7. A vault with no page at all gets a page "Index", which opens.
8. Otherwise open the last open page if it still exists, else the page titled
   "Index", else the first page.

Any error goes to the toast. Cancel in a dialog of step 2-4 leaves the vault
that was open before on screen; if the vault asked about is itself the active
one (as at start), the window is left without a vault.

`vault_open` steps, only in `src-tauri/src/lib.rs:487-542`:
`layout::require_vault` (`core/src/layout.rs:206`), `guide::refresh_on_open`
(`core/src/guide.rs:387`), `layout_migration::move_flat_tree_file`
(`core/src/layout_migration.rs:559`), `ontology::migrate_storage`,
`vault_import::finish_interrupted_import` (`core/src/vault_import/write.rs:422`),
set the active vault, start the file watcher. All but the first and last only
log a warning. `cerbruno/src/vault.rs:27` `Vault::open` does none of these.

**GAP (bug in the old app, by reading):** `vault::vault_set_active`
(`core/src/vault.rs:410`) looks only in `vaults.toml`, while the selector also
lists auto-registered vaults. Opening an auto-registered one therefore fails
after step 5 with "vault_set_active: vault not found: <id>", before its pages
load. `vault_update_last_page` (`core/src/vault.rs:422`) has the same limit.
Fix it in core or decide on it; do not copy it.

### vault-01 Vault switching (`vault-selector`)
- Scope: UI
- Sees and does: Enter or a click on a row closes the selector and runs the
  open flow. Unsaved edits of the old vault are saved first.
- Backend: the open flow above; `vault_list` `core/src/vault.rs:366`,
  `load_state` `core/src/state.rs:32`, `get_vault_path` `core/src/vault.rs:471`.
  Port: `src-tauri/src/lib.rs:487-542`, stores 659-756.
- Tests: `vault/vault-open.e2e.ts` "opens the seeded vault", "lists the vault
  pages"; `vault/autosave-leave.e2e.ts` "keeps an edit when another vault is
  opened at once". None for an auto-registered vault.

### vault-02 Replace old switcher (`vault-selector`)
- Scope: UI (the narrow-window part belongs with the tree drawer)
- Sees and does: the toolbar shows a button with the Cerbo icon and the vault
  name, accessible name "Switch vault: <name>"; it opens the selector. Without
  a vault the button reads "Add vault" and starts the add flow. In a narrow
  window the button is in the tree drawer. Window title: "<page> — <vault>",
  else the vault name, else "Cerbo". The name is the **registry** name;
  cerbruno today shows the folder name.
- Backend: registry name, `vault::registered_with_id` `core/src/vault.rs:256`.
- Tests: `vault/window-toolbar.e2e.ts`, `vault/vault-open.e2e.ts`.

### Empty state (in code; no requirement)
- Sidebar: "Add a vault to get started." and a button "Add Vault".
- Main area: "Welcome to Cerbo. Add a vault to begin." with "Add vault to
  begin", "New vault" and "Add vault from git".
- With a vault but no open page: "Select a page from the sidebar, or create a
  new one."
- Tests: `empty/empty-state.e2e.ts` "shows the add-vault prompt".

---

## B. Vault selector

A modal 20% from the top, at most 600px wide, list at most half the window
high and scrolling. Heading "Switch Vault" and an "Esc" button that closes it.

Rows, in registry order (hand-registered first, then auto-registered): icon,
name, path, then "✓" on the open vault or "folder missing". The path is
shortened in the middle so "/<folder name>" always stays visible
(`src/lib/vault-path.ts`, 12 lines); its tooltip is the full path, or "Folder
missing: <path>". Every row has a remove button that is always visible: "X",
tooltip "Remove <name> from the list (files stay)", accessible name "Remove
<name> from the list".

Keys: Down or `j`, Up or `k` (wrap around), Home, End; Enter opens; Delete asks
to remove; Esc closes. The missing-folder list is read again on each open.

Footer: "New vault"; "Add vault" ("Adding…"; both disabled while loading);
"Remove missing (N)" only when N > 0, tooltip "Remove every vault whose folder
no longer exists"; "Show folder" when a vault is open, tooltip "Open the
vault's folder in the file manager".

No vaults: "No vaults yet."; Enter starts adding one.

### vault-03 Keyboard-triggered vault selector (`vault-selector`)
- Scope: UI
- Sees and does: Ctrl+O opens and closes it. Ctrl+Shift+O starts the add flow
  without showing it. Command mode has "Switch vault" and "Add vault".
- Backend: none. Actions: `src/lib/actions.ts:237-306`.
- Tests: none for either key. `vault/command-palette.e2e.ts` covers command mode.

### vault-04 Vault selector behavior (`vault-selector`)
- Scope: UI
- Sees and does: as above; the open vault is preselected.
- Backend: `vault_list` `core/src/vault.rs:366`, `missing_vaults`
  `core/src/vault.rs:352`.
- Tests: `vault/vault-open.e2e.ts` "shows the vault path in the selector",
  "tells same-named vaults apart and truncates a long path in the middle".
  None for the arrow keys.

### vault-05 Add vault from selector (`vault-selector`)
- Scope: UI. "Add vault from git" in the footer is phone only: OUT.
- Sees and does: "New vault" closes the selector and opens the New vault
  dialog; "Add vault" closes it and opens the folder picker.
- Backend: vault-07 and vault-08.
- Tests: `vault/vault-storage.e2e.ts` "creates a new vault in storage…".

### vault-06 Vault entries show the Cerbo icon (`vault-selector`)
- Scope: UI
- Sees and does: icon at line height before each name, readable in both
  themes, not announced by a screen reader. It must be `src/favicon.svg`
  itself, not a second copy.
- Backend: none. Embed that file in the binary.
- Tests: none e2e.

---

## C. Adding a vault

### vault-07 Native folder picker (`native-vault-selection`)
- Scope: UI
- Sees and does: "Add vault" opens the system folder dialog at once, starting
  in the home folder. Choosing a folder registers and opens it, with busy text
  "Adding vault...". Cancel changes nothing. Errors go to the toast.
- Backend: `vault_add` `core/src/vault.rs:240`. It refuses a missing path, a
  folder without `.cerbo` (the message names the fitting `cerbo vault move`), a
  folder already registered, an old-layout folder, and a copy of a registered
  vault. Port: `quickAddVault`, stores 1039-1082.
- **GAP:** the name is the whole last path segment, so `notes.cerbo` is listed
  as "notes.cerbo", while auto-registration names it "notes". Use
  `vault_folder::stem` (`core/src/vault_folder.rs:57`).
- **GAP:** a folder `x.cerbo` that is no vault is registered first and only then
  fails to open ("Not a Cerbo vault (no cerbo.toml): …"), so a dead entry stays
  in the list. Check `layout::detect` before registering.
- Tests: none; WebDriver cannot drive the native dialog. cerbruno needs a
  picker that a test can answer.

### vault-08 Create a vault in storage (`vault-storage`)
- Scope: UI
- Sees and does: dialog "New vault".
  - "Name", focused, placeholder "Notes".
  - "Folder (optional)", placeholder "Cerbo's vault storage", with "Choose…";
    the chosen folder gets `/<slug>.cerbo` appended.
  - Hint: "Leave empty to keep the vault in `<storage>`, as `<slug>.cerbo`", or
    with a folder "The folder must be missing or empty, and its name must end
    in .cerbo."
  - Problems: "Enter a name for the vault.", "The name needs a letter or a
    digit.", "The folder name must end in .cerbo." They stay hidden until a
    name is typed.
  - "Cancel" and "Create" ("Creating…"; disabled until valid). Enter submits;
    Esc and a click outside close, but not while busy. Errors show inside.
  - On success the dialog closes and the vault opens.
- Backend: `vault_create_named(ctx, name, path, true)` `core/src/vault.rs:716`,
  `storage_dir` `core/src/storage.rs:121`. Port: `create`
  `src-tauri/src/storage.rs:50-66` (trimming, "enter a name for the vault"),
  `src/lib/vault-storage.ts` (90 lines).
- Note: it downloads two bundled ontologies, so it can take seconds and works
  offline with a logged warning only. Never run it on the UI thread.
- Tests: `vault/vault-storage.e2e.ts` "creates a new vault in storage as
  <slug>.cerbo, and shows that folder", "wants a chosen folder to end in .cerbo".

---

## D. Adding a vault from git

Command "Add vault from git", also in the empty state. Steps: form, then if
needed sign-in or "create a new vault here", then progress.

**Form.** Intro: "Clone a vault repository into Cerbo's vault storage, or into a
folder that is missing or empty. Its attachments are downloaded too."
- "Repository URL" with an HTTPS / SSH switch; placeholders
  `https://forge.example/you/notes.git` and `git@forge.example:you/notes.git`.
- "Folder (optional)" with "Choose…" and the storage hint of vault-08.
- "Name": follows the folder, else the repository name without `.git` and
  `.cerbo`, until the person edits it.
- Problems: "Enter the repository URL."; "Remove the password from the URL;
  Cerbo signs in with your SSH key."; "Remove the user name or token from the
  URL; Cerbo asks for credentials and keeps them in the system credential
  store."; and the folder suffix one.

**Sign-in.** "User name", "Personal access token", "Stored in the system
credential store once the clone works." Both required; a refused token is
cleared.

**Empty repository.** "The repository is empty. Cerbo can create a new vault in
its vault storage (or: in <path>), with this repository as its remote. Nothing
is committed until you commit."

Esc and a click outside do nothing while busy. Sources: `CloneVaultDialog.svelte`
(348), `src/lib/clone-vault.ts` (231), `src/lib/remote-url.ts` (76).

### vault-09 Clone into storage (`vault-storage`)
- Scope: UI
- Sees and does: an empty folder field clones into `<storage>/<slug>.cerbo`.
  Then the vault opens; an old-layout clone lands in the migration dialog.
- Backend: `clone_vault_to_storage` `core/src/git/clone.rs:338`.
- Tests: `vault/vault-storage.e2e.ts` "clones into storage as <slug>.cerbo and
  warns about a repository without .cerbo.git".

### vault-10 Clone path must end in .cerbo (`vault-folder-name`)
- Scope: UI
- Sees and does: Clone stays disabled with "The folder name must end in .cerbo."
- Backend: core refuses it too, before contacting the remote; `has_suffix`
  `core/src/vault_folder.rs:49`.
- Tests: core `clone_into_a_folder_without_the_cerbo_suffix_is_refused_before_anything_changes`
  (`core/tests/vault_git_clone.rs:779`). No e2e for the clone field.

### vault-11 Warning for a repository without the suffix (`vault-folder-name`)
- Scope: UI
- Sees and does: under the URL, not blocking: "The repository is not named like
  a Cerbo vault; rename it to <slug>.cerbo.git so a plain git clone gives the
  folder <slug>.cerbo."
- Backend: `url_warning` `core/src/vault_folder.rs:162`. Use it; do not port the
  TypeScript copy.
- Tests: as vault-09.

### vault-98 Add a vault by cloning (`vault-git`, neighbour)
- Scope: UI
- Sees and does: the whole dialog. A second copy of a registered vault is
  refused, naming the folder it is registered at. After success: "N attachments
  were not downloaded; the next sync downloads them." when that applies.
- Backend: `clone_vault` `core/src/git/clone.rs:310`, `CloneOptions` :47,
  `CloneOutcome` :68. It runs in the app process, not in cerboid. Port:
  `clone_answer` and its prompt type, `src-tauri/src/git.rs:65-205`.
- Tests: `vault/clone-vault.e2e.ts` "clones a vault repository, registers it
  with its id and opens it", "refuses a second copy of the same vault, naming
  the folder it is registered at", "asks before making a new vault in an empty
  repository", "sets the switch from a pasted URL and rewrites the URL when
  flipped (desktop)", "clones over SSH after asking whether to trust the host".

### vault-99 Clone progress (`vault-git`, neighbour)
- Scope: UI
- Sees and does: "Connecting…", "Receiving…", "Resolving…", "Checking out…",
  "Downloading attachments…", "Registering the vault…". Spinner while the total
  is unknown, then a bar with counts such as "137 / 1370 objects · 1.3 KiB". It
  never goes back within a stage.
- Backend: `CloneStage`, `CloneProgress`, `ProgressSink`
  `core/src/git/progress.rs:16,34,51`. Port: the throttle,
  `src-tauri/src/clone_progress.rs:1-82` (one update per 100 ms, but always the
  first and last of a stage; the test delay
  `CERBO_TEST_CLONE_PROGRESS_DELAY_MS`).
- Tests: `vault/clone-vault.e2e.ts` "shows a spinner, then a bar with counts,
  while it clones (desktop)".

### vault-100 Asking for credentials (`vault-git-credentials`, in the active change `add-vault-git`; neighbour, clone and fetch part)
- Scope: UI, shared with the git area
- Sees and does: the sign-in step above; for SSH a passphrase question or "trust
  this host?" with the key's fingerprint. The clone then runs again with the
  answer. Cancel shows the refusal as the error.
- Backend: `Credentials` `core/src/git/credentials.rs:367`, `with_prompt` :410;
  `HostKey` `core/src/git/ssh.rs:262`. Test store: `CERBO_TEST_CREDENTIAL_FILE`.
- Tests: `vault/git-credentials.e2e.ts`, `vault/clone-vault.e2e.ts` (SSH case).

---

## E. Vault info

Command "Vault info", also in the ⋯ menu. `VaultInfoDialog.svelte` (629 lines),
`src/lib/vault-info.ts` (327).

### vault-12 Vault info layout (`vault-info`)
- Scope: UI
- Sees and does, top to bottom:
  - Heading: the vault name, with a pencil "Rename vault" (vault-14).
  - The path (tooltip "ID <id>") with "Copy path" and "Show in file manager".
  - "Counting…" until the numbers arrive.
  - "Size on disk" (vault-13).
  - "Objects": total, then one chip per type with its plural name, in the order
    of core's type table; "N in trash"; "N not downloaded".
  - "Git" (vault-102): Branch (or "detached HEAD"), Commits, Last commit (short
    hash, subject, author, date), First commit (when more than one),
    Uncommitted, "Remote N to push, M to pull", remotes. A submodule shows
    "Repository submodule, <dir>".
  - Footer: "Remove from list", "Close".
- Backend: `vault_stats` `core/src/vault_stats.rs:100` (walks the vault: worker
  thread).
- Tests: `vault/vault-git-history-info.e2e.ts` "shows the vault path, objects
  and commit count".

### vault-13 Size breakdown (`vault-info`)
- Scope: UI (its phone scenario: OUT)
- Sees and does: total such as "137 MB · N files", one stacked bar and a legend
  of the non-empty parts with size and share ("<1%" for tiny ones), in this
  order: Page text, Metadata, Databases & views, Attachments, Trash, Git
  history, Git LFS, Other. For a submodule: "Git history lives outside the
  vault, in the code project's repository." The bar's accessible name lists the
  parts.
- Backend: `DiskUsage` `core/src/vault_stats.rs:17`. Port from `vault-info.ts`:
  `formatBytes`, `sizeSegments`, `shareText`.
- Tests: the same case checks the bar, its parts and its accessible name; unit
  tests in `src/lib/vault-info.test.ts`.

### vault-14 Rename a vault with its folder (`vault-folder-name`)
- Scope: UI
- Sees and does: the pencil turns the heading into a field "Vault name" with
  Cancel and "Rename" ("Renaming…"). Hint: "Its folder becomes <slug>.cerbo (a
  vault inside a code project keeps its folder)." Problem: "The name needs a
  letter or a digit." Esc leaves only the edit. A failure shows inside, for
  example that the folder exists already.
- Backend: `rename_vault` `core/src/vault_move.rs:366`, given `close_in_daemon`
  :755. Port: `release_vault` `src-tauri/src/storage.rs:183-194` (stop the
  watcher, let go of the vault) and `renameVault` stores 808-823 (save first;
  reopen the vault whether or not the rename worked).
- Tests: `vault/vault-storage.e2e.ts` "renames the open vault and its folder
  from Vault info".

### vault-102 Git setup in Vault info (`vault-git`, neighbour)
- Scope: UI, shared with the git area
- Sees and does: "This vault is not in git." with "Enable git" and an optional
  URL; a remote "none" with "Add remote"; "Change" beside a remote. The URL
  field has the HTTPS / SSH switch: it follows a pasted URL and flipping
  rewrites it, dropping an SSH user and port on the way to HTTPS. "Working…"
  while busy. After a remote is set, Sync starts, and the numbers refresh.
- Backend: daemon calls `GitInit`, `GitRemote`, `GitSync` (`core/src/rpc/mod.rs`).
  Port: `src-tauri/src/git_setup.rs` (52 lines), `src/lib/remote-url.ts` (76).
- Tests: `vault/vault-git-setup.e2e.ts`.

### vault-15 Show a vault's folder (`vault-storage`)
- Scope: UI (`cerbo vault path` is CLI)
- Sees and does: "Show folder" in the selector, "Show in file manager" here,
  command "Open vault in file manager". Failure: "Could not open the folder: …".
  About shows the storage folder (section J).
- Backend: `get_vault_path` `core/src/vault.rs:471`, `storage_dir`
  `core/src/storage.rs:121`. Opening it uses a Tauri plugin
  (`src-tauri/src/storage.rs:217`); cerbruno needs its own opener.
- Tests: `vault/vault-storage.e2e.ts` "shows the folder of the open vault in the
  vault menu and the storage in About".

---

## F. Removing a vault from the list

### vault-16 Remove a vault from the desktop (`vault-management`)
- Scope: UI (its phone scenario: OUT)
- Sees and does: from a row's button, Delete, picking a missing vault, "Remove
  missing (N)", the command "Remove vault from list", or Vault info. Always asks:
  - Title "Remove vault from list?" or "Remove N vaults from list?".
  - One vault: `"<name>" will be removed from Cerbo's list. Its files stay in
    <path>; Add vault brings it back.`
  - One missing: `"<name>" will be removed from Cerbo's list. Its folder <path>
    no longer exists.`
  - Several missing: `These vaults' folders no longer exist; they will be
    removed from Cerbo's list: "a", "b".` At most 5 names, then "and N more".
  - "Cancel" is preselected; arrows switch, Enter presses, Esc cancels.
    "Remove" becomes "Removing…".
  - Asked from the selector, it returns there, after Cancel too.
  - Removing the open vault saves its edits first, then opens the vault that
    became active, or leaves the window without one.
- Backend: `vault_remove` `core/src/vault.rs:309`, `vault_remove_missing` :358.
  Port: `src/lib/vault-remove.ts` (27 lines), stores 883-949.
- Tests: `vault/vault-remove.e2e.ts` "marks a vault whose folder is gone and
  offers to remove the missing ones", "removes one vault from the list after
  asking, and keeps its files", "removes every vault whose folder is gone". None
  on desktop size for removing the open vault.

---

## G. Dialogs that stand between a vault and its pages

They own the keyboard: no app shortcut runs behind them. Esc cancels, Enter runs
the main button, neither while busy. A click outside does **not** close the
migration and fetch dialogs. Errors show inside and the dialog stays.

### vault-21 Required rename in the desktop app (`vault-folder-name`)
- Scope: UI (its phone sentence: OUT)
- Sees and does: "Rename the vault folder". "Every Cerbo vault folder ends in
  .cerbo, so you and other programs can tell it is a vault. The folder of <name>
  does not, so it is renamed before the vault opens. Its pages and git history
  stay as they are." Then From and To paths, "Cancel", "Rename folder"
  ("Renaming…"). Then the vault opens.
- Backend: `move_vault` `core/src/vault_move.rs:176`, `suggested_path`
  `core/src/vault_folder.rs:77`. Port: `folder_check`
  `src-tauri/src/storage.rs:87-102`, `vault_folder_rename` :108-118.
- Tests: `vault/vault-storage.e2e.ts` "asks to rename a vault folder without
  .cerbo before it opens, and Cancel leaves it closed", "renames the folder to
  <slug>.cerbo and opens the vault".

### vault-22 Migration offered in the desktop app (`vault-layout-migration`)
- Scope: UI
- Sees and does: "Update the vault layout". "<name> uses the old layout, where
  Cerbo kept everything in a hidden .cerbo/ folder. This version keeps vault data
  at the vault root, so other tools and a git host can read it." The path.
  "Migration puts these at the vault root: <list>. Your pages keep their ids and
  files." If one was cut short: "An earlier migration of this vault was
  interrupted; Migrate finishes it." "Cancel" and "Migrate" ("Migrating…").
  Guide-file warnings show in the toast after the vault opened.
- Backend: `layout_migration::check` `core/src/layout_migration.rs:630`,
  `migrate_named` :141. Port: `migrate_registered`
  `src-tauri/src/vault.rs:204-238` (keeps the registry id, heads the README with
  the registry name), `src/lib/vault-migration.ts` (143 lines).
- Tests: `migration/migration-dialog.e2e.ts` "shows the migration dialog before
  any page", "Cancel changes nothing and leaves the vault closed", "Migrate,
  declining the repository, moves the vault to the flat layout and opens it".

### vault-23 Safety commit before migration (`vault-layout-migration`)
- Scope: UI
- Sees and does: for a vault alone in its folder, a second, main button, which
  Enter runs:
  - no repository: "Create repository and migrate", with "Cerbo can first create
    a git repository in the vault folder and commit the vault as it is now, then
    commit the migration, so the old layout stays one step back in history."
  - its own repository: "Commit and migrate", with "This vault is a git
    repository: Commit and migrate commits its current state first, then the
    migration. Migrate alone commits nothing."
  - Without a git author the identity dialog comes first; Cancel there returns
    here with nothing changed.
- Backend: `git::migrate::migrate_named` `core/src/git/migrate.rs:108`;
  `cerbo_identity` `core/src/git/commit.rs:44`, `current_identity` :84,
  `set_cerbo_identity` :55.
- Tests: `migration/migration-git.e2e.ts` (2 cases),
  `migration/migration-own-repo.e2e.ts` (3 cases, one a failure that moves
  nothing).

### vault-24 Migration inside another repository (`vault-layout-migration`)
- Scope: UI
- Sees and does: no git button. Notices, in this order, each when it applies:
  - "This vault is inside the git repository at <path>, which Cerbo does not
    manage."
  - "The vault folder also holds files that are not part of the vault: <5 names>
    and N more."
  - "Commit your work in that repository first: migration moves files and adds
    new ones at the vault root."
  - "We recommend moving the vault into a folder of its own, so that only vault
    files sit at its root."

  Migrate stays disabled until "I have read this and want to migrate the vault
  where it is" is ticked.
- Backend: `MigrationCheck` `core/src/layout_migration.rs:600`, `shared` :623.
- Tests: `migration/migration-shared.e2e.ts` "warns about the extra files and
  recommends moving the vault", "enables Migrate only after the user confirms".
  The case inside a foreign repository has no e2e.

### vault-25 Vaults from before the URI change are refused (`vault-layout-migration`)
- Scope: UI
- Sees and does: "This vault cannot be migrated: <reason>." and only "Cancel".
  Enter does nothing.
- Backend: `too_old` `core/src/layout_migration.rs:260`.
- Tests: `migration/migration-too-old.e2e.ts` "explains why and offers Cancel
  only", "Enter does not migrate", "Cancel closes the dialog and changes nothing".

### vault-101 Uninitialised submodule (`vault-git`, in the active change `add-vault-git`; neighbour)
- Scope: UI
- Sees and does: "Vault data not fetched". "<name> is a submodule of a code
  project that was cloned without its submodules, so its folder is empty. Fetch
  downloads this vault only; the project itself is not changed." The path,
  "Project: <path>", "Cancel", "Fetch" ("Fetching…"). A private remote asks to
  sign in. Then the vault opens under the id of its own `cerbo.toml`, which may
  differ from the registry's.
- Backend: `Call::VaultFetch` `core/src/rpc/mod.rs:913`. Port: `fetch_check`
  `src-tauri/src/vault.rs:85-98`, the long call `src-tauri/src/git_sync.rs:77`
  (a fresh connection, 600 s limit), `src/lib/vault-fetch.ts` (46 lines).
- Tests: `vault/vault-git-submodule.e2e.ts` (3 cases).

### vault-17 Move a vault (`vault-storage`)
- Scope: UI for finishing a move; starting one is CLI in the old app too, and
  the spec asks for nothing more.
- Sees and does: when a move was cut short, a bar under the toolbar: "The move
  of “<name>” was cut short", "It goes from <from> to <to>. Finish it here or
  with cerbo vault move <id>.", button "Finish move" ("Moving…"), an error in
  the bar. Then the vault opens if it is the active one. The bar also appears
  after a rename that failed half-way.
- Backend: `pending` `core/src/vault_move.rs:102`, `move_vault` :176 with no
  target. Port: stores 826-861, `move_to_storage` `src-tauri/src/storage.rs:198`.
- Tests: no e2e. Rust: `a_move_cut_short_after_the_rename_is_reported_and_finished`
  (`src-tauri/src/storage.rs:296`), `cerboid/tests/vault_close.rs:205`.

---

## H. Import

Command "Import vault…" (found by "obsidian" and "tolaria" too). Header "Import
vault", steps "1 Source", "2 Folder", "3 Target", "4 Preview". Enter goes on;
Esc and a click outside close, not while busy; no Back on the first step.
`ImportVaultDialog.svelte` (291 lines), `src/lib/import-vault.ts` (93).

The change `add-vault-import-ui` is still open in `openspec/changes`; its e2e
and docs tasks are not done.

### vault-94 Import dialog offers Obsidian first (`vault-import-ui`)
- Scope: UI
- Sees and does: cards "Obsidian" ("A folder with .obsidian/"), chosen at the
  start, then "Tolaria" ("A folder of notes with type: frontmatter"). Note:
  "Your notes are only read. The source folder is never changed."
- Backend: `Format` `core/src/vault_import/mod.rs:44`.
- Tests: `vault/import-vault-dialog.e2e.ts` "opens from command mode on the
  Source step with Obsidian chosen", "switches the source app with its card".

### vault-95 Format mismatch is surfaced (`vault-import-ui`)
- Scope: UI
- Sees and does: "<App> folder", "No folder chosen", "Choose…". After choosing:
  "Detected Obsidian (<reason>)." or "This looks like a Tolaria vault." with
  "Switch to Tolaria", which holds back Next.
- Backend: `detect` `core/src/vault_import/scan.rs:23`, `UNDETECTABLE` :11.
  Port: `import_detect` `src-tauri/src/vault.rs:410-416`.
- **GAP:** a folder that is neither format gets no hint at all.
- Tests: "goes to the Folder step, named after the chosen app, with Next held
  back until a folder is chosen", "goes back to the Source step with the choice
  kept". The mismatch has no e2e.

### vault-96 Preview before writing (`vault-import-ui`)
- Scope: UI
- Sees and does:
  - Target: "Create a new vault" (chosen at the start; "Empty folder for the
    vault" with "Choose…", and "Vault name", first the source folder's name) or
    "Add to an existing vault" (a list, at first the open vault).
  - Preview: "N pages[, N canvases] and N attachments (size), N links rewritten,
    N relations.", then lists that unfold, at most 50 lines each: "N unresolved
    links stay as text", "N canvas files not JSON Canvas, imported as
    attachments", "N skipped", "N unreferenced files, imported as attachments".
  - Import: "Reading notes…", "Preparing d of t", "Adding to the vault d of t",
    "Updating the search index…", with a bar. At the end the vault opens.
- Backend: `plan_import` `core/src/vault_import/plan.rs:133`, `report` :87,
  `run_import_with_progress` `core/src/vault_import/write.rs:173`, `Progress`
  :165, `check_target_outside_source` :112. Port: `import_run`
  `src-tauri/src/vault.rs:352-388` (all checks before the first write, then
  create, then import).
- **GAP:** ambiguous links, renamed pages and warnings are in the report but not
  shown. A new vault's folder must end in `.cerbo`; the dialog neither says so
  nor appends it, so the import fails at the end. Append `<slug>.cerbo` as
  vault-08 does.
- Tests: none e2e past the Folder step. Rust:
  `plan_is_a_dry_run_that_writes_nothing`,
  `imports_into_a_new_vault_and_registers_it`,
  `progress_runs_through_staging_committing_and_indexing`,
  `target_inside_the_source_is_refused_before_any_write`,
  `unknown_vault_id_and_non_empty_new_folder_fail` (`src-tauri/src/vault.rs`).

### vault-97 Repeat import needs confirmation (`vault-import-ui`)
- Scope: UI
- Sees and does: checkbox "Import again anyway (makes a second copy)".
- Backend: `check_repeat` `core/src/vault_import/write.rs:290`.
- **GAP:** the spec wants Import blocked. The old app always shows the checkbox
  and tells of the repeat only as an error after Import was pressed. Call
  `check_repeat` when the preview opens.
- Tests: Rust `repeat_import_is_refused_unless_forced`; no e2e.

---

## I. The background service after an update

### vault-18 Replace an older daemon (`daemon-version-handover`)
- Scope: UI
- Sees and does: nothing to do by hand. The Agent panel's header says "Restarted
  Cerbo's background service after an update". States: connecting, connected,
  unavailable with the reason and a retry.
- Backend: `connect_or_replace` `core/src/rpc/launch.rs:145` (waits up to 10 s:
  never on the UI thread). Port: `DaemonLink`, `src-tauri/src/agent.rs:34-356`:
  one event connection with backoff from 0.5 to 10 s and a ping every 2 s, a
  pool of call connections, the note.
- Note: `find_daemon_binary` :22 takes `$CERBOID_BIN`, then a `cerboid` next to
  the program, then `PATH`. The cerbruno package must ship or find one.
- Tests: `cerboid/tests/handover.rs` "an_older_daemon_is_asked_to_exit_and_a_new_one_serves",
  "two_updated_clients_at_once_end_up_on_one_new_daemon". No e2e of the note.

### vault-19 Older client never replaces a newer daemon (`daemon-version-handover`)
- Scope: UI
- Sees and does: the service shows as unavailable: "this cerbo (protocol N) is
  older than the running cerboid (protocol M); update Cerbo". Vaults still open,
  since pages do not go through the service.
- Backend: `older_client_error` `core/src/rpc/launch.rs:184`. cerbruno has its
  own Cargo workspace: it must be built from the same `core`, or the two apps
  replace each other's service.
- Tests: `cerboid/tests/handover.rs` "an_older_client_never_stops_a_newer_daemon".

---

## J. Saved state, About, warnings

### vault-103 Window size is saved on every close (`application-lifecycle`, neighbour)
- Scope: UI
- Sees and does: the window opens at the size it was closed at, whether closed
  by the window manager or by Quit. Maximised or minimised keeps the last normal
  size. Below 320x240 or broken values are ignored.
- Backend: `WindowBounds` `core/src/ui_settings.rs:60`. Port:
  `src-tauri/src/window.rs:16-129`.
- Tests: `vault/window-size.e2e.ts` "saves the size on a window-manager close".

### vault-20 Cerbo blocks (`vault-guide-files`)
- Scope: SHARED, with one message to show
- Sees and does: broken markers in `README.md` or `AGENTS.md` show a toast
  "Warning: <text naming the file>" with "Dismiss" after the change that hit
  them.
- Backend: `collecting_warnings` `core/src/guide.rs:437`. Port:
  `off_main_reporting` `src-tauri/src/lib.rs:94-113`, `src/lib/guide-warnings.ts`
  (16 lines). It wraps every operation that changes vault files.
- **GAP:** on opening a vault the warning goes to stderr only.
- Tests: none e2e.

### Saved UI settings (in code; no vault requirement)
Two files that both apps share, so cerbruno must keep the fields it does not use.
- `ui.toml` (`core/src/ui_settings.rs:10`): theme, sidebar width (200-600, at
  first 260), left and right panel shown, right panel tab, zoom, last SPARQL
  query, window size; per vault: collapsed folders, active view, hidden types
  (at first Attachment and Memory, :56). `merge_ui_settings` :88 changes only
  the fields given, but keeps the old zoom: zoom needs its own write.
- `fontSize` is loaded and never used (a TODO, stores 370).
- `state.toml` (`core/src/state.rs:9`): active vault, last open page per vault.
  Always write with `state::update` :51, which locks; cerboid writes it too.
- `ui.toml` has no lock. Two apps open at once overwrite each other's last write.
- First start: `get_context` `src-tauri/src/lib.rs:50-70` makes the default files
  and runs `migrate_if_needed` (`core/src/migration.rs:4`).
- For its whole life the app holds the shared lock `AppLock::shared`
  (`core/src/app_lock.rs:32`), so no bulk rewrite runs beside it. cerbruno must.

### About Cerbo (in code; the storage row is part of vault-15)
Rows: Version, Commit, Commit date, Build, Platform, Tauri, WebView, Daemon,
Protocol, Config, Cache, Vault storage, License. "Copy info" turns to "Copied"
for 1.5 s; "Close"; Esc. In cerbruno Rune replaces Tauri and WebView. Port:
`src-tauri/src/info.rs` (155 lines) and the build-time version
(`build-support/version.rs`, `nix/pkgs.nix:31`). Tests: `vault/vault-git-history-info.e2e.ts` "shows the
version and the commit of the build".

### File watcher (in code; spec `vault-outside-changes`, another area)
Opening a vault starts it, and a rename or move must stop it first.
`start_watcher` `src-tauri/src/index.rs:217-308`, plus three worker threads.

---

## K. SHARED: core does it, cerbruno calls it

No screen of their own. "Call" says what cerbruno has to do.

| Id | Spec: requirement | Core | Call |
|---|---|---|---|
| vault-26 | `vault-management`: Vault is a folder with cerbo.toml | `core/src/layout.rs:179,206` | `require_vault` before opening; use the registry name |
| vault-27 | `vault-management`: vault_id_from_path helper | `core/src/vault.rs:1541` | to match `--vault PATH` to a registered vault |
| vault-28 | `vault-management`: vault remove works on both registries | `core/src/vault.rs:309` | through vault-16 |
| vault-29 | `vault-management`: Remove vaults whose folder is gone | `core/src/vault.rs:358` | through vault-16; the printed text is CLI |
| vault-30 | `vault-storage`: Storage folder | `core/src/storage.rs:74,121` | show a broken `storage.toml` as an error |
| vault-31 | `vault-storage`: Vault folder in storage | `core/src/storage.rs:128`, `core/src/vault_move.rs:412` | run `rename_id_folders` on start, before listing (`src-tauri/src/storage.rs:135`) |
| vault-32 | `vault-folder-name`: Vault folder suffix | `core/src/vault_folder.rs:99` | check before opening (vault-21) |
| vault-33 | `vault-folder-name`: Vaults inside another repository are exempt | `core/src/vault_folder.rs:92` | nothing; `require` covers it |
| vault-34 | `vault-folder-name`: Slug from the vault name | `core/src/vault_folder.rs:23` | for the live hints, instead of the TypeScript copy |
| vault-35 | `vault-folder-name`: Folder name of a clone | `core/src/vault_folder.rs:141,149` | to fill the clone form |
| vault-36 | `vault-layout-migration`: Migrate command | `core/src/layout_migration.rs:135` | through vault-22 |
| vault-37 | `vault-layout-migration`: Migration refuses to overwrite | same | show the error in the dialog |
| vault-38 | `vault-layout-migration`: Interrupted migration resumes | same, `core/src/layout.rs:180` | show the "interrupted" line |
| vault-39 | `vault-layout-migration`: Old layout is not read | `core/src/layout.rs:206` | never create anything in the folder first |
| vault-40 | `vault-auto-registration`: Unified vault list with is_auto flag | `core/src/vault.rs:366` | list both; the old UI shows no "(auto)" mark |
| vault-41 | `vault-cwd-auto-discovery`: Path-to-ID matching uses canonical paths | `core/src/vault.rs:1541` | with vault-27 |
| vault-42 | `vault-identity`: Vault carries its own id | `core/src/vault_identity.rs:25,42` | nothing |
| vault-43 | `vault-identity`: Registry id is the vault's own id | `core/src/vault.rs:216` | read the list again after a fetch or migration: an id can change |
| vault-44 | `vault-guide-files`: README block | `core/src/guide.rs:349,370` | nothing |
| vault-45 | `vault-guide-files`: AGENTS block | `core/src/guide.rs:378` | nothing |
| vault-46 | `vault-guide-files`: When blocks are updated | `core/src/guide.rs:387` | `refresh_on_open` in the open flow |
| vault-47 | `vault-guide-files`: Guide files are not pages | page listing in core | nothing |
| vault-48 | `daemon-version-handover`: Graceful exit on update | `cerboid/src/server.rs` | nothing |
| vault-49 | `daemon-version-handover`: Daemon too old to be asked | `core/src/rpc/launch.rs:268` | show the error with its pid |

Rust tests: `core/tests/vault_git_clone.rs`, `core/tests/vault_git_migrate.rs`,
`cerboid/tests/handover.rs`, `cerboid/tests/vault_close.rs`, and the unit tests
beside each module.

The `vault-import` engine: `core/src/vault_import/` with its own unit tests and
fixtures. The dialog (section H) is the only caller cerbruno needs.

| Id | `vault-import` requirement | What the dialog has to do |
|---|---|---|
| vault-50 | Source format detection | vault-95 |
| vault-51 | Source folder is read-only | say so on the first step |
| vault-52 | Notes become pages | nothing |
| vault-53 | Page title | nothing |
| vault-54 | Page dates | nothing |
| vault-55 | Skipped files | list "N skipped" |
| vault-56 | Wikilink rewriting | count; list the unresolved |
| vault-57 | Markdown links to notes | nothing |
| vault-58 | Attachments | count and size |
| vault-59 | Frontmatter type | nothing |
| vault-60 | Frontmatter relationships | count the relations |
| vault-61 | Frontmatter literals | nothing |
| vault-62 | Obsidian tags and aliases | nothing |
| vault-63 | Frontmatter removed from page body | nothing |
| vault-64 | Import ontology | nothing |
| vault-65 | One import per source and vault | vault-97 |
| vault-66 | All-or-nothing write | `finish_interrupted_import` in the open flow |
| vault-67 | Index after import | show it as the last stage |
| vault-68 | Dry run | the Preview step |
| vault-69 | Import report | the Preview step; see the gap in vault-96 |

---

## L. OUT

| Id | Spec: requirement | Reason |
|---|---|---|
| vault-70 | `vault-management`: Initialize vault | CLI `cerbo init` |
| vault-71 | `vault-management`: Repository discovery by walk-up | CLI: starts from the current folder |
| vault-72 | `vault-management`: CLI dispatch uses walk-up helper as default vault resolver | CLI |
| vault-73 | `vault-management`: vault list shows auto-registered vaults with (auto) marker | CLI output |
| vault-74 | `vault-management`: vault approve subcommand | CLI |
| vault-75 | `vault-init`: Init Command | CLI |
| vault-76 | `vault-init`: Idempotent Init | CLI |
| vault-77 | `vault-import`: Interactive target selection | CLI prompt; the Target step replaces it |
| vault-78 | `vault-import`: Non-interactive target selection | CLI flags |
| vault-79 | `vault-auto-registration`: Auto-register CWD-discovered vault | CLI; a window has no current vault folder |
| vault-80 | `vault-auto-registration`: vault approve command | CLI |
| vault-81 | `vault-auto-registration`: init does not register the enclosing vault | CLI |
| vault-82 | `vault-cwd-auto-discovery`: CWD vault auto-discovery | CLI |
| vault-83 | `vault-cwd-auto-discovery`: Effective vault resolution priority | CLI |
| vault-84 | `vault-symlink`: Repository discovery for `cerbo symlink` | CLI |
| vault-85 | `vault-symlink`: Fixed output location at `<vault-root>/cerbo/` | CLI |
| vault-86 | `vault-symlink`: Tree projection from page metadata | CLI |
| vault-87 | `vault-symlink`: Symlink target form | CLI |
| vault-88 | `vault-symlink`: Conflict detection and abort | CLI |
| vault-89 | `vault-symlink`: Full rebuild semantics | CLI |
| vault-90 | `vault-symlink`: Atomic two-phase swap | CLI |
| vault-91 | `vault-symlink`: Safe-wipe rule | CLI |
| vault-92 | `vault-symlink`: Slug fallback for pages without `cerbo:slug` | CLI |
| vault-93 | `vault-symlink`: Skip non-page objects | CLI |

---

## In the code, in no vault spec

- The empty state texts (section A).
- The "Index" page made in a vault with no pages, and the order last page,
  "Index", first page.
- The bar for a move cut short (vault-17): the spec asks only that a move can be
  resumed.
- Selector keys `j`, `k`, Home, End, Delete, and its closing on Esc.
- Attachments not downloaded, told after a clone or fetch.
- "Copy info" in About.
- `vault_relocate` (`src-tauri/src/vault.rs:50`) is a command no vault screen
  described here uses.

## Not checked

- Nothing was run: no build, no test, neither app.
- The gaps come from reading the code; the auto-registered vault one deserves a
  failing test first.
- Where a line says "none e2e", no case was found in `e2e/specs`.
