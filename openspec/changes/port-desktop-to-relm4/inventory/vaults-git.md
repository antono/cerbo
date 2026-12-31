# Inventory: vault management and git

Scope: vault selector, add / new / clone / import / migrate / fetch / rename / move / remove, Vault info, and all git UI (indicator, Commit & sync, remote notices, conflicts, credentials, SSH, identity, vault history, History tab, commit at exit). Written from the code at the branch point; where spec and code differ the row says "DIFF". Example numbers are 137.

Conventions

- Source files without a folder are in `src/lib/`. `+layout` is `src/routes/+layout.svelte`, `+page` is `src/routes/+page.svelte`, `stores` is `stores.svelte.ts`.
- e2e files without a folder are in `e2e/specs/vault/`, without the `.e2e.ts` ending; `migration/` and `empty/` are the sibling folders. `-` means no e2e today.
- Weight: 3 = the area is unusable without it, 2 = normal feature, 1 = detail.
- "Name" in backticks such as `commit-sync` is the current `data-testid`. Keep it as the widget name (`set_widget_name`) of the GTK widget, so the scenarios in section 4 carry over one to one. State the tests read from `data-*` attributes is listed in section 3.4.
- "Daemon" is cerboid; `Call::X` is `cerbo_core::rpc::Call::X`.

## 1. Features

### 1.1 Opening a vault, empty state, startup

| id | feature | exact behaviour that matters | spec requirement | current source | existing e2e | weight | verdict |
|---|---|---|---|---|---|---|---|
| vaults-git-01 | Startup order | Before the window: `rename_id_folders`. Then object types, UI settings, `vault_list` + `state_load`, unfinished-move check, `openVault(active vault)`, daemon link. The app holds `AppLock::shared`. | vault-storage: Vault folder in storage | stores, src-tauri/src/lib.rs | vault-open | 3 | port |
| vaults-git-02 | Open the active vault | `state.toml` `activeVaultId` names it; overlay text "Opening vault…" while it runs. Vault name shows in the toolbar vault button. | vault-selector: Vault switching | stores `openVault` l.683 | vault-open | 3 | port |
| vaults-git-03 | Open sequence | Save the editor (leave hooks) → migration check → fetch check → folder check → `vault_open` → set active → hidden types → pages → collapsed folders → active view → objects → prefix map → page. The first check that answers opens its dialog and stops there: nothing else of the vault is loaded. | vault-layout-migration: Migration offered in the desktop app; vault-git: Uninitialised submodule; vault-folder-name: Required rename in the desktop app | stores l.683-756 | migration/*, vault-git-submodule, vault-storage | 3 | port |
| vaults-git-04 | First page after opening | Vault with no pages: create "Index". Else last open page, else the page titled "Index", else the first page. | vault-selector: Vault switching | stores l.729-750 | vault-open | 3 | port |
| vaults-git-05 | Remember last page | Each page opened is saved per vault (`vault_update_last_page`) and restored on the next open. | vault-selector: Vault switching | stores | - | 2 | port |
| vaults-git-06 | Work done on open | Refresh the AGENTS.md block when outdated, turn a leftover `tree.toml` into a view, migrate old ontology storage, take back an interrupted import. Failures are logged to stderr only and never stop the open. | vault-guide-files; vault-import: All-or-nothing write | src-tauri/src/lib.rs `vault_open` l.487 | - | 3 | port |
| vaults-git-07 | Old layout refused | `require_vault` refuses a `.cerbo/` vault before the watcher starts (the watcher would create `vault/` in it). | vault-layout-migration: Old layout is not read | lib.rs l.499 | migration/migration-dialog | 3 | port |
| vaults-git-08 | Open failure | The error text goes to the error toast; the overlay closes. | - | stores | - | 2 | port |
| vaults-git-09 | Auto-registered vaults | They are listed, but `core::vault::vault_set_active` looks only in the manual registry, so picking one fails after `vault_open` with "vault_set_active: vault not found: <id>" and no pages load. DIFF: bug in the present app. Do not copy it: approve the vault first, or ignore this error (see open questions). | vault-auto-registration | core/src/vault.rs l.410, stores l.712 | - | 2 | port (fixed) |
| vaults-git-10 | Empty state, sidebar | No vaults: text "Add a vault to get started." and button "Add Vault". | vault-selector: Add vault from selector | sidebar component | empty/empty-state | 3 | port |
| vaults-git-11 | Empty state, main area | "Welcome to Cerbo. Add a vault to begin." with buttons "Add vault to begin", "New vault", "Add vault from git". | vault-selector: Add vault from selector | +page l.165-176 | - | 2 | port |
| vaults-git-12 | Error toast | One at a time, 5 s, button "Dismiss". Guide-file warnings use it as lines "Warning: <text>". | vault-guide-files | +layout, guide-warnings.ts | - | 2 | port (AdwToast) |
| vaults-git-13 | Outside changes: lists follow | A page made, renamed or removed on disk appears, changes or leaves in the tree; links to it resolve or break. No vault reload. | vault-outside-changes: Lists follow objects changed outside the app | src-tauri/src/index.rs l.412 | outside-objects | 3 | port |
| vaults-git-14 | Outside changes: one reload per burst | Events are collected until the vault is quiet for 200 ms, then one `vault-objects-changed`. | vault-outside-changes | index.rs l.39, 412 | outside-objects | 2 | port |
| vaults-git-15 | Outside changes: a text save reloads nothing | Only a change of what a list shows (type, title, path...) counts; saving `page.md` does not. | vault-outside-changes | index.rs `apply_changes` l.389 | outside-objects | 2 | port |

### 1.2 Vault button and vault selector

| id | feature | exact behaviour that matters | spec requirement | current source | existing e2e | weight | verdict |
|---|---|---|---|---|---|---|---|
| vaults-git-16 | Toolbar vault button | Cerbo icon (decorative), vault name, chevron; opens the selector. Without a vault it says "Add vault" and starts the add flow. `toolbar-vault`. | vault-selector: Replace old switcher; Vault entries show the Cerbo icon | WindowToolbar.svelte l.174-190 | vault-open, window-toolbar | 3 | port |
| vaults-git-17 | Vault button in the narrow window | The toolbar has no vault button; the tree drawer shows it (`drawer-vault`). | vault-selector: Replace old switcher | PanelOverlay.svelte l.105 | responsive-layout | 2 | port |
| vaults-git-18 | Open with Ctrl+O | Toggles; closes other dialogs first. Also command "Switch vault". | vault-selector: Keyboard-triggered vault selector | actions.ts l.237, +layout | vault-remove | 3 | port |
| vaults-git-19 | Active vault preselected | Selection starts on the active vault, which carries a check mark. | vault-selector: Vault selector behavior | +layout | - | 2 | port |
| vaults-git-20 | Keyboard moves | Up/Down and k/j wrap around; Home/End; Enter opens; Delete asks to remove; Esc closes. | vault-selector: Vault selector behavior | +layout | - | 3 | port |
| vaults-git-21 | Mouse | A click on a row opens it, a click outside closes the selector. | vault-selector: Vault selector behavior | +layout | vault-storage | 3 | port |
| vaults-git-22 | Row content | Icon, name, absolute path; tooltip is the full path. `vault-row` with the vault id. | vault-selector: Vault selector behavior | +layout | vault-open | 2 | port |
| vaults-git-23 | Path truncated in the middle | The head is cut with an ellipsis, the last segment (`/vault.cerbo`) always stays whole. Same-named vaults stay distinguishable. | vault-selector: Vault selector behavior | vault-path.ts | vault-open | 2 | port |
| vaults-git-24 | Missing vault mark | `vault_missing` is asked each time the selector opens; such rows show "folder missing" (`vault-missing`). | vault-management: Remove vaults whose folder is gone | +layout | vault-remove | 2 | port |
| vaults-git-25 | Picking a missing vault | Asks to remove it instead of opening it. | vault-management: Remove a vault from the desktop | +layout | - | 2 | port |
| vaults-git-26 | Remove button per row | `vault-remove`; also the Delete key. | vault-management: Remove a vault from the desktop | +layout | vault-remove | 2 | port |
| vaults-git-27 | Remove missing (N) | Shown only when N > 0; removes all of them after one confirmation. `vault-selector-remove-missing`. | vault-management: Remove vaults whose folder is gone | +layout | vault-remove | 2 | port |
| vaults-git-28 | Footer: New vault | Closes the selector, opens New vault. `vault-selector-new`. | vault-selector: Add vault from selector | +layout | vault-storage | 2 | port |
| vaults-git-29 | Footer: Add vault | Closes the selector, starts the folder picker flow. | vault-selector: Add vault from selector | +layout | - | 2 | port |
| vaults-git-30 | Footer: Show folder | Opens the open vault's folder in the file manager. `vault-selector-show-folder`; only with a vault open. | vault-storage: Show a vault's folder | +layout, storage.rs `vault_show_folder` | vault-storage | 2 | port |
| vaults-git-31 | Selector without vaults | Text "No vaults yet."; Enter starts Add vault. | vault-selector: Add vault from selector | +layout | - | 1 | port |
| vaults-git-32 | "Add vault from git" in the selector footer | Shown only on a phone (`vault-selector-clone`). | vault-git: Add a vault by cloning | +layout | - | 1 | skip: phone only; the command stays |
| vaults-git-33 | Import from the selector | DIFF: the proposal of `add-vault-import-ui` names the selector as an entry; the code offers only the command "Import vault…". | vault-import-ui: Import dialog offers Obsidian first | +layout, actions.ts l.299 | - | 1 | port (as the code; adding the entry is an open question) |

### 1.3 Add, new, show folder, remove, rename, move

| id | feature | exact behaviour that matters | spec requirement | current source | existing e2e | weight | verdict |
|---|---|---|---|---|---|---|---|
| vaults-git-34 | Add vault: folder picker | Ctrl+Shift+O or "Add vault". Native picker, folders only, starts in the home folder. Cancel changes nothing. | native-vault-selection: Native folder picker | stores `quickAddVault` l.1052 | - | 3 | port (gtk::FileDialog) |
| vaults-git-35 | Add vault: register and open | Overlay "Adding vault...". Name = the last path segment, unchanged, so `notes.cerbo` is registered as "notes.cerbo" although Clone strips the suffix. Then the vault opens. | native-vault-selection | stores l.1066-1074, core `vault_add` | - | 3 | port |
| vaults-git-36 | Add vault: refusals | Core refuses a missing path, a folder without `.cerbo` (names a suggested one) and a vault whose id is registered already; text goes to the toast. | vault-folder-name: Vault folder suffix | core/src/vault.rs l.240 | - | 2 | port |
| vaults-git-37 | New vault dialog | Name (focused, placeholder "Notes"), Folder (optional, placeholder "Cerbo's vault storage", "Choose…"), Cancel, Create. Enter creates; Esc and outside click close, except while busy. | vault-storage: Create a vault in storage | NewVaultDialog.svelte | vault-storage | 3 | port |
| vaults-git-38 | New vault: where it goes | Folder empty: "Leave empty to keep the vault in <storage>, as <slug>.cerbo", updated while typing the name. | vault-storage: Create a vault in storage; vault-folder-name: Slug from the vault name | vault-storage.ts, NewVaultDialog | vault-storage | 2 | port |
| vaults-git-39 | New vault: validation | Create is disabled while there is a problem; the text shows only once a name is typed. Order: no name, no letter or digit, folder does not end in `.cerbo`. | vault-folder-name: Vault folder suffix | vault-storage.ts `newVaultProblem` | vault-storage | 2 | port |
| vaults-git-40 | New vault: result | Created with README heading = name, bundled ontologies fetched from the network (a failure is not fatal), registered, opened. "Creating…" while busy; an error stays in the dialog. | vault-storage: Create a vault in storage; vault-init | storage.rs l.44, core `vault_create_named` | vault-storage | 3 | port |
| vaults-git-41 | Open vault in file manager | Command; same action as "Show folder". | vault-storage: Show a vault's folder | actions.ts l.278 | vault-storage | 2 | port |
| vaults-git-42 | Remove vault: confirmation | One vault: "Remove vault from list?"; several: "Remove N vaults from list?". Message texts in 3.2. Buttons Cancel (selected first) and Remove / "Removing…". | vault-management: Remove a vault from the desktop | VaultRemoveDialog, vault-remove.ts | vault-remove | 3 | port |
| vaults-git-43 | Remove vault: effect | Unregisters only and drops the vault's cache; files stay. Returns to the selector if it was asked from there. | vault-management: Remove a vault from the desktop | stores, core `vault_remove` | vault-remove | 3 | port |
| vaults-git-44 | Remove the open vault | The next registered vault becomes active and opens; with none left the empty state shows. | vault-management: Remove a vault from the desktop | stores | vault-remove | 2 | port |
| vaults-git-45 | Confirmation dialog keys | Arrows switch between Cancel and confirm, Enter presses the selected one, Esc cancels, other keys do nothing; Tab walks the buttons when there is extra content. | - | ConfirmationDialog.svelte | vault-remove | 2 | port (AdwAlertDialog; default response = cancel) |
| vaults-git-46 | Folder rename required | A flat vault whose folder lacks `.cerbo` (and is not inside a repository) is not opened; dialog "Rename the vault folder" with From and To. | vault-folder-name: Required rename in the desktop app | FolderRenameDialog, storage.rs l.87 | vault-storage | 3 | port |
| vaults-git-47 | Folder rename: Rename folder | Moves to `<slug>.cerbo` beside it, updates the registry, opens the vault. "Renaming…" while busy. An error stays in the dialog and the unfinished-move bar is checked. | vault-folder-name: Required rename in the desktop app | stores `runFolderRename` l.788 | vault-storage | 3 | port |
| vaults-git-48 | Folder rename: Cancel | Nothing changes. The vault stays closed; another vault that was open stays open. | vault-folder-name: Required rename in the desktop app | stores l.764 | vault-storage | 2 | port |
| vaults-git-49 | Rename from Vault info | Pencil turns the heading into an input with Cancel and Rename. Note "Its folder becomes <slug>.cerbo (a vault inside a code project keeps its folder)." | vault-folder-name: Rename a vault with its folder | VaultInfoDialog | vault-storage | 2 | port |
| vaults-git-50 | Rename: effect | Editor saved, watcher released, folder moved, registry name and README heading changed, vault opened again on success and on failure. An existing target outside storage is refused. | vault-folder-name: Rename a vault with its folder | stores l.808, core `rename_vault` | vault-storage | 2 | port |
| vaults-git-51 | Id-named folders in storage | Renamed at startup, silently; result lines and warnings go to stderr. | vault-storage: Vault folder in storage | storage.rs l.135 | - | 2 | port |
| vaults-git-52 | Unfinished move bar | Bar under the toolbar, whichever vault is open: "The move of “X” was cut short", from and to paths, the CLI command, button "Finish move". `move-pending`. | vault-storage: Move a vault | MoveOfferBar.svelte | - | 2 | port (AdwBanner is one line; use a custom revealer row) |
| vaults-git-53 | Finish move | Overlay "Moving vault…", bar "Moving…"; on success the bar goes and the vault opens again if it is the active one; on failure the error shows in the bar. | vault-storage: Move a vault | stores l.838 | - | 2 | port |
| vaults-git-54 | Storage folder in About | Row "Vault storage". | vault-storage: Show a vault's folder | vault-info.ts, storage.rs l.35 | vault-storage | 1 | port (About is in another inventory) |

### 1.4 Clone ("Add vault from git")

| id | feature | exact behaviour that matters | spec requirement | current source | existing e2e | weight | verdict |
|---|---|---|---|---|---|---|---|
| vaults-git-55 | Dialog and entry | Command "Add vault from git" and the empty state. Fields: Repository URL, Folder (optional) with "Choose…", Name. Enter submits. | vault-git: Add a vault by cloning | CloneVaultDialog.svelte | clone-vault | 3 | port |
| vaults-git-56 | HTTPS / SSH switch | A two-button switch follows the typed URL and rewrites it when flipped; unknown text (a local path) stays as typed; placeholder follows the kind. Rules in 2.6. | vault-git: Git setup in Vault info | RemoteUrlField, remote-url.ts | clone-vault, vault-git-setup | 2 | port |
| vaults-git-57 | URL checks before sending | Empty; password in an ssh:// URL; user or token in an https URL. The URL is not echoed back. | vault-git-credentials: HTTPS token authentication | clone-vault.ts `formProblem` | - | 2 | port |
| vaults-git-58 | Warning for the repository name | Shown when the last segment is not `<x>.cerbo(.git)`; cloning goes on. | vault-folder-name: Warning for a repository without the suffix | clone-vault.ts `cloneUrlWarning` | vault-storage | 1 | port |
| vaults-git-59 | Folder empty: storage | "Leave empty to keep the vault in <storage>, as <slug>.cerbo". | vault-storage: Clone into storage | CloneVaultDialog | vault-storage | 2 | port |
| vaults-git-60 | Choose… | Picks a parent folder; the field gets `<parent>/<slug>.cerbo`. | vault-folder-name: Folder name of a clone | CloneVaultDialog, `joinPath` | - | 2 | port |
| vaults-git-61 | Folder must end in .cerbo | "The folder name must end in .cerbo." blocks Clone. | vault-folder-name: Clone path must end in .cerbo | CloneVaultDialog | - | 2 | port |
| vaults-git-62 | Default name | From the folder, else from the URL, without `.git` and `.cerbo`; follows both until the person edits it. | vault-git: Add a vault by cloning | `defaultCloneName` | clone-vault, vault-storage | 2 | port |
| vaults-git-63 | Clone, register, open | The vault keeps the id of its `cerbo.toml`, is registered and opens; the dialog closes. | vault-git: Add a vault by cloning | git.rs l.134-212 | clone-vault | 3 | port |
| vaults-git-64 | Spinner, then bar | Stage label + "…"; a spinner while there is no total, then a bar with "137 / 1370 objects · 1.2 MiB". | vault-git: Clone progress | clone-vault.ts, CloneVaultDialog | clone-vault | 2 | port |
| vaults-git-65 | Progress never goes back | Within one stage and total a smaller `done` is ignored, the larger byte count is kept. | vault-git: Clone progress | `mergeProgress` | - | 1 | port |
| vaults-git-66 | Progress throttle | At most one update per 100 ms, but always the first of a stage and the last of the one before. | vault-git: Clone progress | clone_progress.rs | - | 2 | port |
| vaults-git-67 | Locked while cloning | Fields disabled; Esc and outside click do nothing. There is no cancel. | vault-git: Clone progress | CloneVaultDialog | - | 2 | port |
| vaults-git-68 | Credentials step | When the remote wants them: message, User name, Personal access token, "Sign in and clone". After a refusal the same step says so. | vault-git-credentials: Asking for credentials | CloneVaultDialog | - | 3 | port |
| vaults-git-69 | SSH questions while cloning | Host trust and key passphrase dialogs over the clone dialog, then the clone runs again. | vault-git-credentials: SSH host key check, Key passphrase | git-auth.svelte.ts | clone-vault | 3 | port |
| vaults-git-70 | Empty repository | Nothing is kept; the dialog explains and offers "Create vault" and Back. The new vault is not committed. | vault-git: Cloning a repository that is not a vault (scenario Empty repository) | CloneVaultDialog | clone-vault | 2 | port |
| vaults-git-71 | Already registered vault | Refused with the folder of the first copy; the new folder is removed and the registry is unchanged. | vault-git: Cloning a vault that is already registered | core `git::clone` | clone-vault | 2 | port |
| vaults-git-72 | Not a vault | Error in the dialog, nothing kept. | vault-git: Cloning a repository that is not a vault | core | - | 2 | port |
| vaults-git-73 | Old-layout vault | Kept and registered; opening it shows the migration dialog. | vault-git: Cloning an old-layout vault | git.rs `OldLayout` | - | 2 | port |
| vaults-git-74 | Notice after cloning | "N attachments were not downloaded; the next sync downloads them." plus the notes, as a toast. | vault-git-lfs: Missing attachment content | `cloneNotice` | - | 1 | port |

### 1.5 Import (change add-vault-import-ui)

| id | feature | exact behaviour that matters | spec requirement | current source | existing e2e | weight | verdict |
|---|---|---|---|---|---|---|---|
| vaults-git-75 | Dialog with four steps | Step row "1 Source", "2 Folder", "3 Target", "4 Preview" with active and done states. Enter = next, Back from step 2 on with choices kept; a new open starts over. | vault-import-ui: Import dialog offers Obsidian first | ImportVaultDialog.svelte | import-vault-dialog | 2 | port (AdwNavigationView or GtkStack) |
| vaults-git-76 | Source cards | Obsidian first and preselected, then Tolaria, each with a hint. | vault-import-ui: Import dialog offers Obsidian first | import-vault.ts `SOURCE_FORMATS` | import-vault-dialog | 2 | port |
| vaults-git-77 | Folder step | Label "Obsidian folder" / "Tolaria folder", picker, "Your notes are only read. The source folder is never changed." Next stays disabled without a folder. | vault-import-ui | ImportVaultDialog | import-vault-dialog | 2 | port |
| vaults-git-78 | Format detection | "Detected Obsidian (<reason>)."; on a mismatch "This looks like a Tolaria vault. Switch to Tolaria" and Next is blocked until switched. | vault-import-ui: Format mismatch is surfaced | `formatMismatch`, vault.rs l.410 | - | 2 | port |
| vaults-git-79 | Target step | "Create a new vault" (default; name = source folder name) or "Add to an existing vault" (default the active one). | vault-import-ui | ImportVaultDialog | - | 2 | port |
| vaults-git-80 | New target folder | The picked path goes to core unchanged. DIFF: the dialog does not say that it must end in `.cerbo`; core refuses it only when Import runs, after the preview. The port should offer `<parent>/<slug>.cerbo` as Clone does. | vault-folder-name: Vault folder suffix | vault.rs l.352-389, core `vault_create` l.689 | - | 2 | port (fixed) |
| vaults-git-81 | Preview | Counts: pages, canvases (only if any), attachments with size, links rewritten, relations. Nothing is written. | vault-import-ui: Preview before writing | ImportVaultDialog, vault.rs l.345 | - | 3 | port |
| vaults-git-82 | Preview details | Expanders: unresolved links, canvas files that are not JSON Canvas, skipped, unreferenced files; at most 50 items each. | vault-import-ui: Preview before writing | ImportVaultDialog | - | 1 | port |
| vaults-git-83 | Repeat import | DIFF: the spec wants a repeat to be told and confirmed before Import; the code always shows "Import again anyway (makes a second copy)" and core refuses at Import unless it is ticked. | vault-import-ui: Repeat import needs confirmation | ImportVaultDialog, core `check_repeat` | - | 2 | port |
| vaults-git-84 | Progress | Bar: preparing 0-45 %, adding 45-90 %, index 95 %; labels in 3.2. Esc does nothing meanwhile. | vault-import-ui | `progressFraction` | - | 2 | port |
| vaults-git-85 | After the import | The target vault opens. A failure shows in the dialog and leaves the vault as it was. | vault-import: All-or-nothing write | ImportVaultDialog | - | 3 | port |
| vaults-git-86 | Target inside the source | Refused before anything is written. | vault-import | vault.rs l.352, core write.rs l.112 | - | 1 | port |

### 1.6 Migration and submodule fetch

| id | feature | exact behaviour that matters | spec requirement | current source | existing e2e | weight | verdict |
|---|---|---|---|---|---|---|---|
| vaults-git-87 | Migration dialog on open | Shown before any page: "Update the vault layout", vault name, path, the sentence of what comes to the root. | vault-layout-migration: Migration offered in the desktop app | MigrationDialog.svelte | migration/migration-dialog | 3 | port |
| vaults-git-88 | Cancel | Changes nothing; the vault stays closed; asked again at the next open. | vault-layout-migration: Migration offered in the desktop app | stores | migration/migration-dialog | 2 | port |
| vaults-git-89 | Migrate | Moves the vault without git and opens it. "Migrating…" while busy. | vault-layout-migration | vault.rs l.198-240 | migration/migration-dialog | 3 | port |
| vaults-git-90 | Create repository and migrate | Offered when the vault is alone in its folder and in no repository. Two commits, "Save vault before layout migration" and "Migrate vault to flat layout". | vault-layout-migration: Safety commit before migration | vault-migration.ts `canCreateRepository` | migration/migration-git | 2 | port |
| vaults-git-91 | Commit and migrate | Offered instead when the vault is its own repository. A detached HEAD fails and moves nothing; plain Migrate still works. | vault-layout-migration: Safety commit before migration | `commitsAroundMigrate` | migration/migration-own-repo | 2 | port |
| vaults-git-92 | Shared folder warnings | Notices in the order foreign-repo, extra-files (5 names, "and N more"), commit-first, move-advice. No git buttons. | vault-layout-migration: Migration inside another repository | `migrationNotices` | migration/migration-shared | 2 | port |
| vaults-git-93 | Confirmation check box | With notices, Migrate stays disabled until it is ticked. | vault-layout-migration: Migration inside another repository | MigrationDialog | migration/migration-shared | 2 | port |
| vaults-git-94 | Too old | "This vault cannot be migrated: <reason>."; Cancel only; Enter does nothing. | vault-layout-migration: Vaults from before the URI change are refused | MigrationDialog | migration/migration-too-old | 2 | port |
| vaults-git-95 | Interrupted migration | "An earlier migration of this vault was interrupted; Migrate finishes it." | vault-layout-migration: Interrupted migration resumes | MigrationDialog | - | 1 | port |
| vaults-git-96 | Keys | Enter = the main button (the git one when offered), Esc = Cancel, outside click does nothing. | vault-layout-migration | MigrationDialog | migration/migration-too-old | 1 | port |
| vaults-git-97 | Identity before a git migration | Asks for name and email when there is none; cancelling it cancels the migration. | vault-git: Commit author | git-identity.svelte.ts | - | 2 | port |
| vaults-git-98 | Guide warnings after migrating | `guideWarnings` go to the toast. | vault-guide-files | stores l.987 | - | 1 | port |
| vaults-git-99 | Vault data not fetched | An empty submodule vault opens this dialog: explanation, vault path, project path, Cancel and Fetch. | vault-git: Uninitialised submodule | NotFetchedDialog.svelte | vault-git-submodule | 2 | port |
| vaults-git-100 | Fetch | Checks out only that submodule on its branch, project unchanged, then opens the vault under the id from its files. "Fetching…" while busy. | vault-git: Uninitialised submodule | vault-fetch.ts, git_sync.rs l.168 | vault-git-submodule | 2 | port |
| vaults-git-101 | Fetch with credentials | Same sign-in and SSH questions as Sync, worded "Fetch". | vault-git-credentials: Asking for credentials | git-auth.svelte.ts | - | 2 | port |
| vaults-git-102 | Fetch cancelled | The vault stays closed, the folder stays empty. | vault-git: Uninitialised submodule | NotFetchedDialog | vault-git-submodule | 1 | port |

### 1.7 Vault info

| id | feature | exact behaviour that matters | spec requirement | current source | existing e2e | weight | verdict |
|---|---|---|---|---|---|---|---|
| vaults-git-103 | Dialog | Command "Vault info" and the no-remote button of the commit dialog. Sections: heading, Size on disk, Objects, Git. "Counting…" while loading. Long content scrolls; Close stays reachable. | vault-info: Vault info layout | VaultInfoDialog.svelte | vault-git-history-info | 2 | port |
| vaults-git-104 | Path row | Path (tooltip "ID <id>"), Copy path, Show in file manager. | vault-info: Vault info layout | VaultInfoDialog | vault-git-history-info | 2 | port |
| vaults-git-105 | Size total | "<size> · N files", 1024-based ("1.3 KB", "137 MB"). The total is the sum of the segments, so a submodule's git directory counts. | vault-info: Size breakdown | vault-info.ts `sizeSegments` | - | 2 | port |
| vaults-git-106 | Stacked size bar | Fixed order: Page text, Metadata, Databases & views, Attachments, Trash, Git history, Git LFS, Other; empty ones left out; tooltip per segment; one accessible label naming all. | vault-info: Size breakdown | VaultInfoDialog | vault-git-history-info | 2 | port |
| vaults-git-107 | Size legend | Swatch, label, size, share ("64%", "<1%"). | vault-info: Size breakdown | VaultInfoDialog | vault-git-history-info | 1 | port |
| vaults-git-108 | Object counts | Chips by type in the order of core's type table, plural names, then "N in trash", "N not downloaded". | vault-info: Vault info layout | `typeRows` | vault-git-history-info | 2 | port |
| vaults-git-109 | Git facts | Branch, Commits, Last commit, First commit (if more than one), Uncommitted, Remote "N to push, M to pull", every remote by name, submodule directory. | vault-info: Vault info layout | VaultInfoDialog | vault-git-history-info | 2 | port |
| vaults-git-110 | Enable git | "This vault is not in git." + button; optional URL; makes the repository and the first commit. The indicator appears without reopening. | vault-git: Git setup in Vault info; Enable git on an existing vault | git_setup.rs l.27 | vault-git-setup | 3 | port |
| vaults-git-111 | Add remote | Row "Remote: none" with the button; the URL is required. | vault-git: Set the remote | git_setup.rs l.35 | vault-git-setup | 3 | port |
| vaults-git-112 | Change remote | "Change" beside `origin`; the same URL again changes nothing and starts no sync. | vault-git: Set the remote | `syncAfterSetup` | vault-git-setup | 2 | port |
| vaults-git-113 | Sync right after setup | Runs once a remote was set or changed; its result shows in the notice card. | vault-git: Git setup in Vault info | VaultInfoDialog | vault-git-setup | 2 | port |
| vaults-git-114 | Setup form keys | Enter confirms, Esc cancels the edit first and closes the dialog only the second time. Same for the rename form. | vault-git: Git setup in Vault info | VaultInfoDialog | vault-git-setup | 1 | port |
| vaults-git-115 | Setup errors | Shown under the field (bad URL, no identity, git failure). | vault-git: Git setup in Vault info | VaultInfoDialog | - | 2 | port |
| vaults-git-116 | Identity before the first commit | Worded "first commit". | vault-git: Commit author | VaultInfoDialog | - | 2 | port |
| vaults-git-117 | Remove from list | Opens the remove confirmation for the open vault. | vault-management: Remove a vault from the desktop | VaultInfoDialog | - | 1 | port |

### 1.8 Git status, commit, exit

| id | feature | exact behaviour that matters | spec requirement | current source | existing e2e | weight | verdict |
|---|---|---|---|---|---|---|---|
| vaults-git-118 | Indicator only for git vaults | `git_status` answers null otherwise and the button is not there. `git-status`. | vault-git: Git indicator opens Commit & sync | GitStatusIndicator.svelte | vault-git-setup | 3 | port |
| vaults-git-119 | Indicator content | Branch icon, change count (only above 0), ↑n, ↓n. One change per changed object or vault file. | vault-git: Status in vault terms | git-status.ts `indicatorView` | vault-git-commit | 3 | port |
| vaults-git-120 | Indicator tooltip | All parts in words, also the accessible name; format in 3.2. | vault-git: Background fetch | `indicatorView` | vault-git-commit, vault-git-sync | 2 | port |
| vaults-git-121 | When it refreshes | Vault change, 400 ms after a save or list change, every 15 s, on window focus, after each git action. Requests are coalesced: one runs, at most one waits. | vault-git: Status in vault terms | git.svelte.ts, GitStatusIndicator | vault-git-commit | 2 | port |
| vaults-git-122 | Click toggles Commit & sync | Closes other dialogs first. There is no separate Sync button. | vault-git: Git indicator opens Commit & sync | GitStatusIndicator | vault-git-sync | 3 | port |
| vaults-git-123 | Command "Commit changes" | Only with a git-backed vault. | vault-git: Commit on request | actions.ts l.534 | vault-git-commit-no-agent | 2 | port |
| vaults-git-124 | Editor saved first | Leave hooks run before the draft request, so typed text is committed. | vault-git: Commit on request | CommitDialog.svelte | - | 3 | port |
| vaults-git-125 | Four modes | commit-sync (changes, remote), commit (changes, no remote), sync (remote only), none. Buttons per mode in 3.2. | vault-git: Commit & sync dialog | git-status.ts `gitDialogMode` | vault-git-commit, vault-git-sync | 3 | port |
| vaults-git-126 | Status line | "main · ↑2 ↓3 · fetched 5 min ago" and variants. | vault-git: Commit & sync dialog | `gitStatusLine` | vault-git-sync | 2 | port |
| vaults-git-127 | Subject | Built by core, read-only, shown at once. | vault-git-commit-message | CommitDialog | vault-git-commit | 3 | port |
| vaults-git-128 | Trailers never shown | No `Cerbo-` or `Co-authored-by` text in the dialog; they are in the commit. | vault-git: Agent drafts the commit message | CommitDialog | vault-git-commit | 2 | port |
| vaults-git-129 | Agent draft | The agent chosen in the Agent tab drafts the description if the daemon is connected; the field stays editable meanwhile. | vault-git: Agent drafts the commit message | git-commit.ts, git_commit.rs l.102 | vault-git-commit | 2 | port |
| vaults-git-130 | Late draft | It never overwrites typed text: "The agent’s draft came after you started writing." + "Use the draft". | vault-git: Agent drafts the commit message | CommitDialog | - | 1 | port |
| vaults-git-131 | Draft timeout | After 30 s the state is `timedOut`, the field stays empty, commit still works, a later answer is ignored. | vault-git: Agent drafts the commit message | git-commit.ts `requestBody` | vault-git-commit | 2 | port |
| vaults-git-132 | No agent, or draft failed | Notes in 3.2; the main button says "Commit without description" while the field is empty and there is no remote. | vault-git: Agent drafts the commit message | `draftNote` | vault-git-commit-no-agent | 2 | port |
| vaults-git-133 | Description cleaned | A surrounding code fence and lines starting with `Cerbo-` or `Co-authored-by:` are dropped. | vault-git-commit-message: Body | `cleanBody` | - | 1 | port |
| vaults-git-134 | Commit & sync | Commits, closes, then syncs. "Commit only" commits without syncing. | vault-git: Commit & sync dialog | CommitDialog | vault-git-sync | 3 | port |
| vaults-git-135 | Vault changed meanwhile | The commit carries the fingerprint; on code `conflict` nothing is committed, the changes load again with a note, the typed text is kept. | vault-git: Commit on request | `changedNote` | vault-git-commit-no-agent | 2 | port |
| vaults-git-136 | Identity before a commit | Dialog when no identity is configured; the commit goes on after saving. | vault-git: Commit author | git-identity.svelte.ts | - | 3 | port |
| vaults-git-137 | Nothing to commit | "Nothing to commit."; with a remote Sync is offered, without one a hint and a "Vault info" button. | vault-git: Commit & sync dialog | CommitDialog | vault-git-commit | 2 | port |
| vaults-git-138 | Keys | Ctrl+Enter = main action, Esc closes. | vault-git: Commit & sync dialog | CommitDialog | vault-git-commit | 2 | port |
| vaults-git-139 | Commit at exit | Quit saves the editor and UI settings, then commits with trigger `exit`: template message, no agent, no push. The prompt says "Committing the vault’s uncommitted changes…", its button "Quitting…", and cannot be closed. | application-lifecycle: Secure Application Exit | ExitConfirmation.svelte, git_commit.rs l.125 | vault-git-exit | 3 | port |
| vaults-git-140 | Commit at exit failed | Title "Changes not committed", the reason, "Quit anyway" and Cancel; Cancel keeps the app and the changes. | application-lifecycle: Secure Application Exit (scenario Exit commit fails) | window-chrome.ts | vault-git-exit | 3 | port |
| vaults-git-141 | Commit at exit unknown | No answer within 10 s + 2 s: "Commit not confirmed"; the indicator is refreshed. | application-lifecycle: Secure Application Exit (scenario Exit commit fails) | git_commit.rs l.143 | - | 2 | port |

### 1.9 Remote changes and sync

| id | feature | exact behaviour that matters | spec requirement | current source | existing e2e | weight | verdict |
|---|---|---|---|---|---|---|---|
| vaults-git-142 | Background fetch | Done by the daemon on open and every 15 minutes. The window subscribes with `remote_changes` only once it can show a notice, so none is lost. | vault-git: Background fetch; Notify about remote changes | agent.rs `show_remote_changes` l.208 | vault-git-sync | 3 | port |
| vaults-git-143 | Notice card | Corner card per vault: "3 new commits on main", up to 5 subjects newest first, "and N more", Later, Sync. Another vault's card starts with its name. | vault-git: Notify about remote changes | RemoteChangesNotice.svelte | vault-git-sync | 3 | port |
| vaults-git-144 | One notice per remote head | The same head again changes nothing, also after Later; a new head replaces the card. | vault-git: Notify about remote changes | git-sync.ts `applyRemoteAhead` | vault-git-sync | 2 | port |
| vaults-git-145 | OS notification | One per vault, updated in place; title "<vault>: 3 new commits on main", up to 3 subjects, "Open Cerbo to sync." | vault-git: One OS notification of remote changes per vault | remote_notification.rs, git_sync.rs l.43 | - | 2 | port |
| vaults-git-146 | No OS notification with focus | With the window focused none is shown and an old one is withdrawn. | vault-git: One OS notification of remote changes per vault | git_sync.rs l.43 | - | 1 | port |
| vaults-git-147 | Withdraw it | After a sync and on Later. | vault-git: One OS notification of remote changes per vault | git-sync.svelte.ts `forgetRemote` | - | 1 | port |
| vaults-git-148 | Sync entries | Notice, commit dialog, command "Sync with remote", after git setup. Only one sync runs at a time in the window. | vault-git: Manual sync | git-sync.svelte.ts `runSync` | vault-git-sync | 3 | port |
| vaults-git-149 | Sync with uncommitted changes | The open vault: the Commit & sync dialog opens, with the sentence why. Another vault: its card shows the refusal as text; "Commit first…" appears in that card only once that vault is the open one. | vault-git: Manual sync | `runSync` | vault-git-sync | 3 | port |
| vaults-git-150 | Identity before a sync | Asked before the first sync. | vault-git: Commit author | `runSync` | - | 2 | port |
| vaults-git-151 | Result texts | "Synced: 3 new commits pulled." and variants (3.2). The card stays until closed. | vault-git: Manual sync | `syncDoneText` | vault-git-sync | 2 | port |
| vaults-git-152 | Sync failed | The error in the card with "Try again". | vault-git: Manual sync | RemoteChangesNotice | - | 2 | port |
| vaults-git-153 | After a sync | Pages, objects and attachments of the open vault load again; the card's commit list goes. | vault-git: Manual sync | `afterSync` | vault-git-sync | 3 | port |
| vaults-git-154 | Attachments not downloaded | Added to the result: "1 attachment is not downloaded yet; the next sync tries again." The next sync downloads them. | vault-git-lfs: Missing attachment content | `syncDoneText` | vault-git-lfs-offline | 2 | port |
| vaults-git-155 | "Not downloaded" in lists and pages | Attachment panel and page placeholder; meant to be read again 150 ms after a `page_changed` event for such an attachment (a sync by an agent or the CLI). DIFF: that event is not forwarded, see 2.4. | vault-git-lfs: Missing attachment content | object-refresh.ts, AttachmentsPanel | vault-git-lfs-offline | 2 | port |
| vaults-git-156 | Stopped sync found on open | `git_conflicts` is asked when a vault opens; the card then says "Sync stopped on N conflicts" with "Resolve conflicts". | vault-git: Conflicts stop sync | `checkStoppedSync` | - | 2 | port |
| vaults-git-157 | Conflicts from an agent or the CLI | Event `sync_conflict` sets the same card and refreshes an open list. | vault-git: Conflicts stop sync | `onGitEvent` | - | 2 | port |

### 1.10 Sync conflicts

| id | feature | exact behaviour that matters | spec requirement | current source | existing e2e | weight | verdict |
|---|---|---|---|---|---|---|---|
| vaults-git-158 | Conflict dialog | Opens by itself when a sync stops. Intro with the number of remote commits and the branch. Nothing was committed or pushed. | vault-git: Conflicts stop sync | SyncConflictsDialog.svelte | vault-git-sync | 3 | port |
| vaults-git-159 | Row | Title, kind label, changed properties, two buttons. | vault-git: Conflicts stop sync | git-sync.ts `conflictKindLabel` | vault-git-sync | 3 | port |
| vaults-git-160 | Take mine / Take theirs | Resolves the object with one side; all buttons are disabled while it works. | vault-git: Conflicts stop sync | `resolveConflict` | vault-git-sync | 3 | port |
| vaults-git-161 | Deleted on one side | Buttons say "Keep the edited page" and "Trash it", on the correct side. | vault-git: Conflicts stop sync (scenario Trashed on one side, edited on the other) | `resolutionLabels` | - | 2 | port |
| vaults-git-162 | Text conflict as a diff | Word diff per disputed place with 3 lines of context, "⋯ N unchanged lines" between; no markers shown. Legend of both colours. | vault-git: Conflicts stop sync | ConflictDiff.svelte, conflict-hunks.ts | vault-git-sync | 3 | port |
| vaults-git-163 | Decide a place | Accept (remote), Reject (keep local), Keep both (local then remote), Undo. "N of M decided". | vault-git: Conflicts stop sync | ConflictDiff | vault-git-sync | 3 | port |
| vaults-git-164 | Use this text | Enabled once every place is decided; sends the whole page text. | vault-git: Conflicts stop sync | `resolvedText` | vault-git-sync | 3 | port |
| vaults-git-165 | Last conflict resolved | The sync goes on by itself: merge commit, push, dialog closes, result card. | vault-git: Conflicts stop sync | `continueSync` | vault-git-sync | 3 | port |
| vaults-git-166 | Finish sync | Shown when all are resolved but the merge was not made (resolved elsewhere, or the push failed). | vault-git: Conflicts stop sync | SyncConflictsDialog | vault-git-sync | 2 | port |
| vaults-git-167 | Abort | "Abort sync…", then "Abort sync" / "Keep". The vault goes back byte for byte. | vault-git: Conflicts stop sync | `abortSync` | vault-git-sync | 3 | port |
| vaults-git-168 | Interrupted step | Only Abort is possible; text in 3.2. | vault-git: Conflicts stop sync | SyncConflictsDialog | - | 1 | port |
| vaults-git-169 | List kept fresh | Read again every 3 s while idle, so what an agent resolves leaves the list. | vault-git: Conflicts stop sync | SyncConflictsDialog | vault-git-sync | 2 | port |
| vaults-git-170 | Merge with agent | Only for the open vault with a connected daemon and a chosen agent. Optional comment, "Send to agent" (Ctrl+Enter); opens the Agent tab and sends the prompt with the objects as context. | vault-git: Conflicts stop sync | `agentMergePrompt` | vault-git-sync | 2 | port |
| vaults-git-171 | Esc layers | Closes the comment, then the abort question, then the dialog. The sync stays stopped. | vault-git: Conflicts stop sync | SyncConflictsDialog | - | 1 | port |

### 1.11 Credentials, SSH, identity

| id | feature | exact behaviour that matters | spec requirement | current source | existing e2e | weight | verdict |
|---|---|---|---|---|---|---|---|
| vaults-git-172 | Sign-in dialog | On `auth_required`: "Sign in to <host>", remote URL without user info, message, User name, token. The call runs again; refused: "The server refused that user name and token." | vault-git-credentials: Asking for credentials | GitSignInDialog.svelte, git-auth.ts | - | 3 | port |
| vaults-git-173 | Secrets in the window | The token field is cleared on submit; the user name is remembered until the app closes; the token never is. | vault-git-credentials: Token storage | git-auth.svelte.ts | - | 2 | port |
| vaults-git-174 | Token stored after success | By core in the OS store, only once the call worked. | vault-git-credentials: Token storage | core credentials.rs | - | 3 | port (core) |
| vaults-git-175 | Cancel sign-in | The operation ends with the last error of the server. | vault-git-credentials: Asking for credentials | git-auth.ts `withCredentials` | - | 2 | port |
| vaults-git-176 | New SSH host | "New SSH host <host[:port]>", key type and fingerprint; "Trust and sync / clone / fetch". The host is trusted only if the fingerprint still matches. | vault-git-credentials: SSH host key check | SshQuestionDialog.svelte | vault-git-setup, clone-vault | 3 | port |
| vaults-git-177 | Key passphrase | "Unlock SSH key <file>", key path; "That passphrase was wrong." and asks again. Kept in the daemon's memory per key. | vault-git-credentials: Key passphrase | SshQuestionDialog | vault-git-setup | 3 | port |
| vaults-git-178 | Changed host key | Refused by core with an error; no question. | vault-git-credentials: SSH host key check | core git/ssh.rs | - | 2 | port (core) |
| vaults-git-179 | Git credentials dialog | Command and the ⋯ menu. Hosts of git vaults with vault names and "Token stored" / "No token stored", Forget per host (disabled without a token). | vault-git-credentials: Forget credentials | GitCredentialsDialog.svelte | git-credentials | 2 | port |
| vaults-git-180 | Forget another host | Field "Other host"; result text in the dialog. | vault-git-credentials: Forget credentials | GitCredentialsDialog | git-credentials | 1 | port |
| vaults-git-181 | No credential store | The note says why and that tokens are not remembered. | vault-git-credentials: Token storage | git.rs l.15 | git-credentials | 1 | port |
| vaults-git-182 | Name and email dialog | Asked before the first commit, sync, migration or setup when neither git nor Cerbo has one; also command "Git name and email", prefilled. Save needs a name and `x@y`. | vault-git: Commit author | GitIdentityDialog.svelte | - | 3 | port |
| vaults-git-183 | Identity lookup failed | The operation goes on; the daemon then answers with its own error. | vault-git: Commit author | git-identity.svelte.ts | - | 1 | port |

### 1.12 Vault history and History tab

| id | feature | exact behaviour that matters | spec requirement | current source | existing e2e | weight | verdict |
|---|---|---|---|---|---|---|---|
| vaults-git-184 | Vault history button | Beside the indicator, git vaults only, toggles the view in the main area; pressed state. | vault-history-view: The toolbar opens the vault history | HistoryButton.svelte | vault-git-vault-history | 2 | port |
| vaults-git-185 | View in the main area | Replaces editor or viewer; Close or opening an object leaves it; the trash replaces it. | vault-history-view: The toolbar opens the vault history | VaultHistory.svelte, +page l.106 | vault-git-vault-history | 2 | port |
| vaults-git-186 | Uncommitted section | Objects and vault files with kind, title and changes ("edited, renamed"); "No uncommitted changes." | vault-history-view: Uncommitted changes head the vault history | VaultHistory | vault-git-vault-history | 2 | port |
| vaults-git-187 | View diff | For diffable types that were created or edited and not deleted. | vault-history-view: View diff shows an object's uncommitted change | vault-history.ts `canViewDiff` | vault-git-vault-history | 2 | port |
| vaults-git-188 | Discard changes | Not for a new object already in the trash. Editor saved first; confirmation "Discard changes to “X”?" with text and button by case (3.2). Makes no commit. | vault-history-view: Discard changes puts an object back as committed | `discardPlan` | vault-git-vault-history | 3 | port |
| vaults-git-189 | Discard results | Edited → last commit's text, also in the editor. New → trash. Trashed or deleted → comes back. | vault-git: Discarding an object's uncommitted changes | info.rs l.146 | vault-git-vault-history | 3 | port |
| vaults-git-190 | Commit list | Newest first, 50 at a time, "Show more" up to 1000; subject, who, when. | vault-history-view: Commits are listed newest first | VaultHistory | vault-git-vault-history | 2 | port |
| vaults-git-191 | Opened commit | One at a time: body, 10-character id, its objects with changes; "This commit changed no vault objects."; no Restore here. | vault-history-view: An opened commit shows its objects | VaultHistory | vault-git-vault-history | 2 | port |
| vaults-git-192 | Preview from a commit | Opens the diff; closing it comes back with the same commit open. | vault-history-view: An opened commit shows its objects | VaultHistory | vault-git-vault-history | 2 | port |
| vaults-git-193 | Open the object | The title is a link only while the object is in the vault. | vault-history-view | ObjectRow.svelte | vault-git-vault-history | 1 | port |
| vaults-git-194 | Reload | On vault, head, branch or limit change, and when the status changes. | vault-history-view | VaultHistory | vault-git-vault-history | 2 | port |
| vaults-git-195 | Object diff view | Word diff in the main area with title bar, "· no changes in the text", Close diff; one part per changed file, with headings when there are several (table name for `tables/<x>.csv`). | desktop-history-panel: Preview shows the commit's change in the main area | ObjectDiff.svelte, object-types.ts | vault-git-history-info, vault-git-object-history | 3 | port |
| vaults-git-196 | File too large | Above 256 KiB: "This file is too large to show its changes." | vault-git: An object's versions around a commit | ObjectDiff, core show.rs l.24 | - | 1 | port |
| vaults-git-197 | History tab | Ctrl+Alt+5. Commits that changed the open object, newest first, at most 200; several can be open. | desktop-history-panel: History entries offer Preview and Restore | HistoryPanel.svelte | vault-git-history-info | 2 | port |
| vaults-git-198 | History tab states | Not in git; "Uncommitted: edited"; no commits yet; "Showing the latest 200 commits." | desktop-history-panel | HistoryPanel | - | 1 | port |
| vaults-git-199 | Entry details | Who ("Anna with agent claude"), when, body, "Old → New" for a rename. | desktop-history-panel | vault-info.ts `entryWho`, `entryRename` | vault-git-history-info | 1 | port |
| vaults-git-200 | Preview | Diffable types only; an attachment offers Restore only. | desktop-history-panel: History entries offer Preview and Restore | HistoryPanel | vault-git-object-history | 2 | port |
| vaults-git-201 | Restore | Puts all files of the object back as a new commit on top ("Restored from abc1234."); history stays whole; editor or viewer reloads. | desktop-history-panel: Restore brings a version back as a new commit | info.rs l.133 | vault-git-history-info, vault-git-object-history | 3 | port |
| vaults-git-202 | Restore over uncommitted changes | Editor saved first, then asks "Restore this version?" / "Replace and restore"; Cancel changes nothing. | desktop-history-panel: Restore brings a version back as a new commit | HistoryPanel | vault-git-history-info | 3 | port |

### 1.13 Not ported

| id | feature | exact behaviour that matters | spec requirement | current source | existing e2e | weight | verdict |
|---|---|---|---|---|---|---|---|
| vaults-git-203 | Phone form of New vault | No Folder field, "Its folder: <x>"; the Add vault button opens New vault. | vault-storage | NewVaultDialog `IS_MOBILE` | - | 1 | skip: Android only |
| vaults-git-204 | SSH refused on the phone | "SSH remotes are desktop-only for now…" texts. | vault-git-credentials: SSH key authentication | remote-url.ts, clone-vault.ts | - | 1 | skip: Android only |
| vaults-git-205 | Android notification id | Stable i32 hash of the vault id. | vault-git: One OS notification of remote changes per vault | remote_notification.rs l.46 | - | 1 | skip: Android only |
| vaults-git-206 | Asset protocol scope | Allows `vault/` for images in the webview when a vault opens. | - | lib.rs l.532 | - | 1 | skip: webview only |

Phone-sized runs of the ported dialogs are not skipped as such: the GTK window can be narrow too. AdwDialog gives the bottom-sheet form and scrolling for free, so one narrow-window reachability test per dialog is enough.

## 2. Backend

### 2.1 How calls run

- Commands that only read core run in-process on the caller's thread. In GTK every one of them must leave the main loop (`relm4::spawn_blocking` or a component `Command`): `vault_list`, `vault_stats`, `list_vault_objects` and all git calls touch the disk or the network.
- Git calls go to the daemon through `DaemonLink` (`src-tauri/src/agent.rs`, l.60-410, no Tauri except the event sink): a small pool of connections (`call`), a fresh connection (`connect_fresh` l.221) for long or subscribing work, and one event connection with reconnect and backoff. It is already generic over `Sink = Arc<dyn Fn(Notice)>` and can be used with a relm4 sender in place of `AppHandle::emit`.
- Errors of daemon calls are `CommandError{code, message, data}`; the codes that change what the UI does are `auth_required`, `ssh_passphrase_required` (data `{key, wrong}`), `ssh_host_unknown` (data `HostKey`), `conflict`, `timed_out`, and the desktop's own `commit_unknown`.
- `ctx` below is `CerboContext{config_dir, cache_dir}`.

### 2.2 Vault commands (in-process)

| command | arguments | behind it | answer |
|---|---|---|---|
| `vault_list` | - | `core::vault::vault_list` | `{vaults:[{id,name,path,is_auto}]}`, ids reconciled with each `cerbo.toml` |
| `state_load` | - | `core::state::load_state` | `{activeVaultId, vaultStates:{id:{lastOpenPage}}}` |
| `vault_add` | name, path | `core::vault::vault_add` | Vault |
| `vault_remove` | id | `core::vault::vault_remove` | - |
| `vault_missing` | - | `core::vault::missing_vaults` | ids |
| `vault_remove_missing` | - | `core::vault::vault_remove_missing` | removed vaults |
| `vault_set_active` | id | `core::vault::vault_set_active` (manual registry only) | - |
| `vault_update_last_page` | vaultId, uuid? | `core::vault::vault_update_last_page` | - |
| `vault_relocate` | id, newPath | `core::vault::vault_relocate`; not used by the window | - |
| `vault_objects_list` | vaultId | `core::vault::list_vault_objects` | objects |
| `vault_open` | vaultId | sequence in 2.5 | - |
| `vault_storage_dir` | - | `core::storage::storage_dir` | path |
| `vault_create` | name, path? | `core::vault::vault_create_named(ctx, name, path, true)` | Vault |
| `vault_folder_check` | vaultId | `folder_check`, 2.5 | `{id,from,to}` or null |
| `vault_folder_rename` | vaultId | `core::vault_move::move_vault(ctx, id, Some(to), close)` | MoveReport |
| `vault_rename` | vaultId, name | `core::vault_move::rename_vault` | `{id,name,previousName,from,to}` |
| `vault_move` | vaultId | `core::vault_move::move_vault(ctx, id, None, close)`; finishes an unfinished move | MoveReport |
| `vault_move_pending` | - | `core::vault_move::pending` | `{id,from,to,state}` or null |
| `vault_show_folder` | vaultId | opens the path; GTK: `gtk::FileLauncher` | - |
| `vault_fetch_check` | vaultId | `fetch_check`, 2.5 | `{path,project}` or null |
| `vault_migration_check` | vaultId | `core::layout_migration::check` | MigrationCheck or null |
| `vault_migrate` | vaultId, git? | `migrate_registered`, 2.5 | `{objects,trash,guideWarnings,git}` |
| `vault_import_detect` | source | `core::vault_import::detect` | `{format,reason}` or null |
| `vault_import_plan` | source, format | `core::vault_import::plan_import(..).report()` | ImportReport |
| `vault_import_run` | source, format, target, force | `import_run`, 2.5 | ImportReport |
| `vault_info` | vaultId | `core::vault_stats::vault_stats` | VaultStats |
| `object_types` | - | `core::object::ObjectType::table` | `[{type,label,plural,diffable}]` |
| `vault_clone` | url, path, name?, initEmpty?, username?, token?, passphrase?, trustHost?, progress channel | `clone_answer`, 2.5; in-process, not through the daemon | CloneAnswer |
| `git_identity` | - | `core::git::current_identity(config_dir)` | `{name,email}` or null |
| `git_identity_set` | name, email | `core::git::set_cerbo_identity` | - |
| `git_credentials_overview` | - | `core::git::credentials::overview(&[(name,path)], os_store())` | `{available,error,hosts:[{host,vaults,stored}]}` |
| `git_logout` | host | `core::git::credentials::forget` | `{host,removed}`; error "no credential store is available: …" |

`home_dir` and the folder dialog are plugins today; GTK: `glib::home_dir()` and `gtk::FileDialog::select_folder`.

### 2.3 Git commands (daemon)

The three marked "null first" return null without a call when `core::git::is_git_backed(path)` is false (git_commit.rs l.54).

| command | arguments | call | answer |
|---|---|---|---|
| `git_status` (null first) | vaultId | `Call::GitStatus{vault}` | `{branch,clean,objects,files,other_files,has_remote,ahead,behind,last_fetch,head}` |
| `git_log` (null first) | vaultId, object?, limit? | `Call::GitLog` | log entries |
| `git_conflicts` (null first) | vaultId | `Call::GitConflicts` | `{branch,remote_commits,interrupted,conflicts}` or null |
| `git_show` | vaultId, commit | `Call::GitShow` | commit with objects and files |
| `git_object_versions` | vaultId, object, commit? | `Call::GitObjectVersions` | `{diffable, files:[{path,before,after,tooLarge?}]}`; without commit: last commit against disk |
| `git_restore` | vaultId, object, commit | `Call::GitRestore` | commit made |
| `git_discard` | vaultId, object | `Call::GitDiscard` | `{result: reverted, trashed, restored or unchanged}` |
| `trash_empty` | vaultId | `Call::TrashEmpty` | - |
| `git_draft_request` | vaultId | `Call::GitDraftRequest` | `{subject,trailers,diffs,omitted,prompt,fingerprint}` or null |
| `git_draft_body` | vaultId, agent, prompt | session calls, 2.5 | text |
| `git_commit` | vaultId, body?, expected? | `Call::GitCommit{body, exit:false, expected, deadline_ms:None}` | `{committed,commit,subject}` |
| `git_exit_commit` | vaultId | `Call::GitCommit{exit:true, deadline_ms}`, 2.5 | same |
| `git_init` | vaultId, remote? | `Call::GitInit`; an empty URL is None | `{branch,commit,remote,…}` |
| `git_set_remote` | vaultId, url | `Call::GitRemote` | `{remote,changed}` |
| `git_sync` | vaultId, username?, token?, passphrase?, trustHost? | `Call::GitSync{merge_only:false, start:None, auth, ssh}`, fresh connection, 600 s | SyncReport |
| `vault_fetch` | same | `Call::VaultFetch{auth, ssh}`, fresh connection, 600 s | `{vault,path,not_downloaded}` |
| `git_resolve` | vaultId, object, resolution?, content?, kind? | `Call::GitResolve` | `{resolved,remaining}` |
| `git_abort` | vaultId | `Call::GitAbort` | `{branch,head}` |
| `git_watch_remote_changes` | - | sets `remote_changes` on the event subscription | - |
| `git_remote_notification` | vaultId, title, body | 2.5 | whether it was shown |
| `git_clear_remote_notification` | vaultId | closes it | - |

`auth` is sent only when both user name (trimmed) and token are given; `ssh` only when a passphrase or a fingerprint is (git_sync.rs l.120-140).

### 2.4 Events

| event | from | payload | used for |
|---|---|---|---|
| `git-event` | daemon, forwarded in agent.rs l.185 | `remote_ahead{vault,branch,head,count,subjects≤20}`, `sync_conflict{vault,branch,remote_commits,conflicts}` | notice cards, conflict list |
| `agent-event` | daemon | here only `page_changed{vault,page,change,origin}` | attachments that got downloaded |
| `vault-objects-changed` | file watcher, index.rs l.412 | `{vaultId}` | reload pages and objects |
| `page-file-changed` | file watcher, index.rs l.446 | `{vaultId,uuid}` | open editor (other inventory) |
| `vault-import-progress` | import thread | `{phase: staging, committing or indexing; done; total}` | import bar |
| `guide-warning` | page commands | `string[]` | toast |
| clone channel | clone thread | `{stage,done,total,bytes}` | clone bar |

DIFF inside the code: `forwarded()` in agent.rs l.269 passes only session, approval, temporary, resync and git events. The daemon's `Event::PageChanged` is not in that list, so the reload in `git-sync.svelte.ts` l.82 never fires for it on the desktop. In the port, add the event to the filter (its payload is `{vault,page,change,origin}`) or reload from the file watcher.

### 2.5 Logic in src-tauri that core lacks

Core, cerboid and cli stay unchanged, so this moves into the new crate (or a shared desktop-support crate, see open questions).

**Open a vault** (`lib.rs` l.487, about 55 lines). `get_vault_path` or "vault_open: vault not found: <id>" → `layout::require_vault` → `guide::refresh_on_open` → `layout_migration::move_flat_tree_file` → `ontology::migrate_storage` → `vault_import::finish_interrupted_import` → set the active path → `start_watcher`. The four middle steps only log.

**Watcher** (`index.rs` l.217-470, about 250 lines). One `notify` watcher on `vault/`, 200 ms quiet period, two workers. The objects worker keeps `HashMap<uuid, Listed>` of what lists show and reports only if an entry differs; after lost events it lists everything again.

**Release and close** (`storage.rs` l.148-195). Before any move or rename: if the vault is the open one, clear the active path and drop the watcher; then `vault_move::close_in_daemon(&DaemonPaths::for_user(&cache_dir), id)`, whose returned connection must be held until the move ends (pass it as the `close` closure). Open the vault again afterwards, also after a failure.

```rust
fn folder_check(ctx: &CerboContext, id: &str) -> Result<Option<FolderRename>, String>   // storage.rs l.87
// None unless layout::detect == Flat and vault_folder::require fails; to = vault_folder::suggested_path(path, Some(name))
fn fetch_check(ctx: &CerboContext, vault_id: &str) -> Result<Option<NotFetched>, String> // vault.rs l.85
// None unless layout::detect == None and git::detect == UninitialisedSubmodule { outer, .. }
fn migrate_registered(ctx: &CerboContext, vault_id: &str, git: bool) -> Result<MigrationDone, String> // vault.rs l.204
// git: git::migrate::migrate_named(cache_dir, path, name, || registered id, cerbo_identity(config_dir)); else layout_migration::migrate_named
fn import_run(ctx, source, format, target: ImportTarget, force, on_progress) -> Result<ImportReport, String> // vault.rs l.352
```

**import_run order.** `plan_import`; existing target: "Vault not found: <id>", `check_target_outside_source`, `require_vault`, `check_repeat` unless forced; new target: `check_new_vault_dir`, `check_target_outside_source`, `vault_create(ctx, path, name, true)` (this one demands `.cerbo`); then `run_import_with_progress`; the report gets the registered id and name.

**clone_answer** (`git.rs` l.100-212, about 110 lines). `Given{auth, passphrase, trust_host}` implements `credentials::Prompt`: each answer is taken once, and `trust_host` says yes only when the offered key has the confirmed fingerprint. `Credentials::new(os_store()).with_prompt(..)`, `CloneOptions{name, init_empty, register_old_layout: true, progress}`; empty path → `clone_vault_to_storage`, else `clone_vault`. Outcomes: cloned `{vault, initialised, notDownloaded, notes}`, oldLayout `{vault}`, emptyRepository, authRequired `{message, rejected}` (`e.is_auth()`), sshPassphraseRequired `{message, key, wrong}`, sshHostUnknown `{message, hostKey}`; anything else is an error text. In GTK this can stay a Rust enum.

**Throttle** (`clone_progress.rs` l.27-80, about 55 lines, free of Tauri: copy it). `offer(progress, now)`: a new stage first sends the held update of the old stage, then the new one, then sleeps `CERBO_TEST_CLONE_PROGRESS_DELAY_MS`; within a stage at most one per 100 ms, the newest is held; `flush()` at the end.

**draft_body** (`git_commit.rs` l.185-300, about 115 lines, free of Tauri: copy it). On a fresh connection: Subscribe to the vault, `SessionCreate{ephemeral:true, text_only:true}`, wait for Idle, `SessionSend(prompt)`, wait for TurnEnded, read the feed, take the agent text after the last user message. 30 s for all; polls every 200 ms and reads the stored feed every 2 s or on Resync. On an error SessionCancel; always SessionEnd; SessionDelete unless the feed has a tool call. Text-only matters: the prompt holds page text, which may carry planted instructions.

**exit_commit** (`git_commit.rs` l.143-180). Budget 10 s from the click, including the git check and the connection; own thread; `deadline_ms` as Unix time; waits 2 s longer. `timed_out` → "the commit did not start within N seconds; the changes are not committed". No answer → code `commit_unknown`, "the commit did not finish within N seconds and may still complete".

**OS notification** (`remote_notification.rs` l.58-92, `git_sync.rs` l.43-75). Focused window: withdraw and answer false. Else one handle per vault, updated in place. GTK: `gio::Application::send_notification(Some("remote-<vault id>"), ..)` and `withdraw_notification` do this without a handle map, if the app has an installed desktop file; else keep `notify-rust`.

### 2.6 Logic in TypeScript to port as pure Rust modules

Port each with its vitest cases (`src/lib/*.test.ts`), they are the best description of the edge cases.

| module | lines | what |
|---|---|---|
| `git-status.ts` | 137 | counts, "fetched … ago", indicator view, dialog mode, status line |
| `git.svelte.ts` | 56 | coalesced status refresh |
| `git-commit.ts` | 195 | draft state, `cleanBody`, `changedNote`, notes |
| `git-sync.ts` | 222 | notice bookkeeping, result texts, conflict labels, agent prompt |
| `git-sync.svelte.ts` | 337 | sync state machine, below |
| `git-auth.ts`, `git-auth.svelte.ts` | 165 + 126 | ask-and-retry loop |
| `git-identity.svelte.ts` | 52 | identity gate |
| `conflict-hunks.ts` | 141 | conflict places |
| `word-diff.ts` | 33 | runs over jsdiff `diffWordsWithSpace` |
| `remote-url.ts` | 76 | https/ssh conversion |
| `clone-vault.ts` | 231 | form checks, names, progress texts |
| `import-vault.ts` | 93 | report texts, progress fraction |
| `vault-migration.ts` | 143 | which buttons, notices |
| `vault-info.ts` | 327 | segments, rows, history words |
| `vault-history.ts` | 146 | which buttons, discard texts |
| `vault-storage.ts`, `vault-fetch.ts`, `vault-remove.ts`, `vault-path.ts` | 90, 46, 27, 12 | small texts and checks |

Core already has part of it: `vault_folder::{slug, folder_name, has_suffix, name_from_url, slug_from_url, url_warning}`. Use these in place of `vaultSlug`, `vaultFolderName`, `hasVaultSuffix`, `repoName`, `cloneUrlWarning`; the warning text differs (core: lower case, backquotes, no full stop), so capitalise it or keep the desktop sentence. Core has no word diff: `git::show::text_diff` is a unified line diff.

**Sync state machine.** State: `remote: map vault → RemoteAhead`, `outcome: map vault → {kind: done, conflicts, uncommitted, error; text}`, `running: Option<vault>`, `conflicts_vault`, `conflicts`, `busy`, `error`.
- `remote_ahead`: same head as held → ignore. Else store it, clear the outcome, refresh the status, notify the OS.
- `run_sync(v)`: return if one runs. Open vault with changes → dismiss the notice, open the commit dialog. Identity gate. Check `running` again. Run with the ask loop. An error matching `/uncommitted/i`: open vault → commit dialog, else outcome `uncommitted`; other errors → `error`. Always refresh the status.
- After a sync: reload pages, objects, attachments of the open vault; forget the remote entry and its OS notification; conflicts → outcome and dialog; else `done`.
- Resolve: `GitResolve`; nothing remaining → sync again and close the dialog on success; else read the list again. Errors stay in the dialog.
- Abort: `GitAbort`, outcome "Sync aborted: the vault is as it was before.", close.

**Ask loop.** `loop { call(typed, ssh) }`: passphrase error → ask, `ssh = {passphrase}`; host error → ask, `ssh = {trustHost: fingerprint}`; `auth_required` → ask with `rejected = typed was given`, `typed = …`, `ssh = None`; a cancelled question ends with the last error. Only the latest SSH answer is sent: a host just trusted is in known_hosts by then.

**Conflict places** (`conflict-hunks.ts`). Split the merged page into lines with their line breaks. A place is a full block `<<<<<<<` … (`|||||||` base, dropped) … `=======` … `>>>>>>>`; an incomplete block, or a lone `=======` under a heading, stays text. A page without any block, or without `merged`, is one place (whole local against whole remote). `both` = local + a line break if it lacks one and remote is not empty + remote. The result is None until every place has a choice. Context: 3 lines on each side that has a place next to it; if at most one line would be hidden, show all.

**URL conversion** (`remote-url.ts`). SSH kinds: `ssh://`, `git+ssh://`, `ssh+git://`, scp-like `user@host:path` (user required). To ssh: `git@host:path`; to https: `https://host/path`; port and user are dropped, IPv6 keeps brackets; a URL of the wanted kind or unknown text is unchanged.

**Size segments** (`vault-info.ts`). `attachments = disk.objects` when all four object parts are 0; `lfs = min(disk.lfs, disk.git)`; `history = git - lfs`; `other = max(0, total - objects - trash - (git unless it is a submodule))`; whole = sum of the parts; empty parts are left out.

**Who made a commit.** Agents from the object's trailer, else co-authors at `@agents.cerbo.invalid`; "Anna with agent claude", or "agent claude" when the author itself is one.

**Byte formats.** Three exist: Vault info 1024-based "1.3 KB", rounded from 10 up; import 1024-based "1.5 KB", always one decimal; clone "1.3 KiB". Keep the texts, share the code.

## 3. User-visible strings

Copy them exactly, with typographic quotes and apostrophes where shown (the texts mix ' and ’). Bold = asserted by an e2e test today.

### 3.1 Commands (palette; label, shortcut, extra search words)

| action id | label | keys | synonyms |
|---|---|---|---|
| vault.switch | Switch vault | Ctrl+O | open vault, vault selector |
| vault.add | Add vault | Ctrl+Shift+O | new vault, register vault |
| vault.new | New vault | | create vault, vault storage, empty vault |
| **vault.clone** | Add vault from git | | **clone**, git clone, repository, remote, forge, new vault |
| **vault.info** | Vault info | | vault, size, disk, statistics, stats, path, git, commits, objects |
| **vault.showFolder** | Open vault in file manager | | show folder, show vault folder, reveal, open folder, vault path, vault storage, where |
| **vault.remove** | Remove vault from list | | delete vault, forget vault, unregister, remove vault, close vault |
| **vault.import** | Import vault… | | **obsidian**, tolaria, import notes, import obsidian vault |
| **git.commit** | Commit changes | | git, commit, save version, record changes |
| **git.sync** | Sync with remote | | git, sync, pull, push, fetch, merge, remote |
| **git.credentials** | **Git credentials** | | git, token, logout, sign out, forget, password, remote |
| git.identity | Git name and email | | git, author, identity, user name, email, commit author |

vault.info, showFolder and remove need an open vault; git.commit and git.sync a git-backed one. Typing "clone", "obsidian" or ">commit" must select the matching command first.

### 3.2 Texts by surface

Selector: "Switch Vault", "No vaults yet.", "folder missing", "New vault", "Add vault", "Remove missing **(1)**", "Show folder". Empty: **"Add a vault to get started."**, "Add Vault".

Remove:
- "Remove vault from list?", "Remove 3 vaults from list?", **"Remove"**, "Removing…", "Cancel"
- `"X" will be removed from Cerbo's list. **Its files stay in** <path>; Add vault brings it back.`
- `"X" will be removed from Cerbo's list. Its folder <path> **no longer exists**.`
- `These vaults' folders no longer exist; they will be removed from Cerbo's list: "A", "B" and 2 more.`
- `These vaults will be removed from Cerbo's list: … . Their files stay where they are.`

New vault: "New vault", "Name", "Folder (optional)", "Choose…", "Create", "Creating…", "Enter a name for the vault.", "The name needs a letter or a digit.", **"The folder name must end in .cerbo."**, "The folder must be missing or empty, and its name must end in .cerbo.", "Leave empty to keep the vault in <storage>, as <folder>".

Clone:
- "Clone a vault repository into Cerbo's vault storage, or into a folder that is missing or empty. Its attachments are downloaded too."
- "Repository URL", "Folder (optional)", "Name", "User name", "Personal access token", "Stored in the system credential store once the clone works."
- "Clone", "Sign in and clone", "Create vault", "Back", "Cancel"
- "Enter the repository URL."
- "Remove the password from the URL; Cerbo signs in with your SSH key."
- "Remove the user name or token from the URL; Cerbo asks for credentials and keeps them in the system credential store."
- "The repository is not named like a Cerbo vault; rename it to **<slug>.cerbo.git** so a plain git clone gives the folder <slug>.cerbo."
- "The repository is empty. Cerbo can create a new vault in its vault storage (or: in <path>), with this repository as its remote. Nothing is committed until you commit."
- Stages: **"Connecting…", "Receiving…", "Resolving…"**, "Checking out…", "Downloading attachments…", "Registering the vault…"; units **objects, deltas, files**: "137 / 1370 objects · 1.2 MiB"
- Placeholders "https://forge.example/you/notes.git", "git@forge.example:you/notes.git"

Import: "Import vault", **"1 Source", "2 Folder", "3 Target", "4 Preview"**, "A folder with .obsidian/", "A folder of notes with type: frontmatter", "Your notes are only read. The source folder is never changed.", **"Tolaria folder"**, "No folder chosen", "Detected Obsidian (<reason>).", "This looks like a Tolaria vault.", "Switch to Tolaria", "Create a new vault", "Empty folder for the vault", "Vault name", "Add to an existing vault", "137 pages, 1 canvas and 3 attachments (1.5 KB), 4 links rewritten, 2 relations.", "2 unresolved links stay as text", "1 canvas file not JSON Canvas, imported as attachments", "2 skipped", "3 unreferenced files, imported as attachments", "Import again anyway (makes a second copy)", "Reading notes…", "Preparing 1 of 137", "Adding to the vault 1 of 137", "Updating the search index…", "Next", "Reading…", "Import", "Importing…".

Migration:
- "Update the vault layout"; "<name> uses the old layout, where Cerbo kept everything in a hidden .cerbo/ folder. This version keeps vault data at the vault root, so other tools and a git host can read it."
- "Migration puts these at the vault root: **cerbo.toml**, … . Your pages keep their ids and files."
- "Cerbo can first create a git repository in the vault folder and commit the vault as it is now, then commit the migration, so the old layout stays one step back in history."
- "This vault is a git repository: Commit and migrate commits its current state first, then the migration. Migrate alone commits nothing."
- "An earlier migration of this vault was interrupted; Migrate finishes it."
- "This vault is inside the git repository at <path>, which Cerbo does not manage."
- "The vault folder also holds files that are not part of the vault: **notes.txt**."
- "Commit your work in that repository first: migration moves files and adds new ones at the vault root."
- "We recommend moving the vault into a folder of its own, so that only vault files sit at its root."
- "I have read this and want to migrate the vault where it is"
- "This vault cannot be migrated: <reason>." where core's reason holds **"before 30 November 2026"**, **".cerbo/ontology-map.json"** and **"cerbo import-vault"**
- "Cancel", "Migrate", "Create repository and migrate", **"Commit and migrate"**, "Migrating…"

Not fetched: "Vault data not fetched"; "<name> is a submodule of a code project that was **cloned without its submodules**, so its folder is empty. Fetch downloads this vault only; the project itself is not changed."; "Project: <path>"; "Fetch", "Fetching…"; "The vault was fetched, but 1 attachment was not downloaded; the next sync downloads them."

Folder rename: "Rename the vault folder"; "Every Cerbo vault folder ends in .cerbo, so you and other programs can tell it is a vault. The folder of **<name>** does not, so it is renamed before the vault opens. Its pages and git history stay as they are."; "From", "To", "Rename folder", "Renaming…".

Unfinished move: "The move of “<name>” was cut short"; "It goes from <from> to <to>. Finish it here or with cerbo vault move <id>."; "Moving…"; "Finish move".

Vault info: "Rename vault", "Copy path", "Show in file manager", "Size on disk", **"Page text"**, "Metadata", "Databases & views", "Attachments", "Trash", "Git history", "Git LFS", "Other", "Git history lives outside the vault, in the code project's repository.", "Objects" (types in plural, **"Notes"**), "137 in trash", "2 not downloaded", "Git", "Branch", "Commits", "Last commit", "First commit", "Uncommitted", "Remote", "2 to push, 3 to pull", **"none"**, "submodule, <dir>", "This vault is not in git.", "Enable git", "Add remote", "Change", "Change remote", "Working…", "Remote URL (optional)", "Remote URL", "Makes a git repository in the vault folder and commits the vault. With a URL, the vault syncs with it right away.", "An https URL without a user name or token (Cerbo asks for credentials when the remote needs them), or an SSH URL that signs in with your SSH key. The vault syncs right away.", "Counting…", "Remove from list", "Close". Accessible label of the bar: "Size on disk: Page text 1.3 KB, …".

Indicator tooltip, parts joined with ", ": "Git: no changes to commit" or "Git: 1 change to commit", "on main", then "not on the remote yet", or **"1 to push"**, "3 to pull", or **"up to date with the remote"**, then **"last fetch never"** / "last fetch 5 min ago"; without a remote "no remote". Ages: never, just now, 5 min ago, 3 h ago, 1 day ago, 2 days ago.

Status line, joined with " · ": branch or "detached HEAD"; "no remote", or "not on the remote yet" / "up to date" / **"↑1"** "↓3"; "fetched 5 min ago".

Commit & sync:

| mode | title | buttons after Cancel |
|---|---|---|
| commit-sync | Commit & sync | **"Commit only"**, "Commit & sync" |
| commit | Commit | **"Commit"**, or **"Commit without description"** while empty |
| sync | Sync | "Sync" |
| none | Commit | none |

- Busy: "Committing…", "Syncing…", "Loading…"
- "Sync moves commits, not loose edits: these changes are committed first, then Cerbo pulls new commits from the remote and pushes yours."
- "Subject", "Description", "Waiting for the agent’s draft… or write your own", "What changed and why (optional)"
- "The agent is drafting a description…"
- "Drafted by the agent. Edit it as you like."
- "No agent is available. Describe the change yourself, or commit without a description."
- "The agent did not answer within **30 seconds**. Commit without a description, or write one."
- "The agent could not draft a description (<reason>). Commit without one, or write one."
- "The agent’s draft came after you started writing.", "Use the draft"
- "The vault changed while this dialog was open (<1 new or different change, 1 no longer there; or: pages changed again>). **Nothing was committed**. Look at the changes below, check the description, and commit again."
- "The changes were committed or undone meanwhile: there is nothing to commit now."
- "Nothing to commit. Sync pulls new commits from the remote and pushes yours." / "Nothing to commit. To sync with another device, add a remote in Vault info."

Quit: **"Quit Application?"**, "Are you sure you want to quit?", "Quit", "Committing the vault’s uncommitted changes…", "Quitting…", **"Changes not committed"**, "Cerbo could not commit the vault’s changes: <reason, holds **"no commit identity"**>. They stay uncommitted in the vault.", "Commit not confirmed", "Cerbo could not confirm the commit of the vault’s changes: <reason>. Cancel to see the vault’s git status before quitting.", **"Quit anyway"**, **"Cancel"**.

Notices and results: "3 new commits on main", "and 2 more", "Later", "Sync", "Syncing…", "Try again", "Resolve conflicts", "Commit first…"; **"Synced: 3 new commits pulled."**, "Synced: 3 new commits pulled and pushed.", **"Synced: 1 new commit merged and pushed."**, **"Synced: local commits pushed."**, "Already up to date.", **" 1 attachment is not downloaded yet; the next sync tries again."**, " 2 attachments are not downloaded yet; the next sync tries again.", **"Sync stopped on 1 conflict"**, "Sync aborted: the vault is as it was before."

OS notification: title "<vault>: 3 new commits on main"; body "• subject" up to 3, "and 2 more", "Open Cerbo to sync."

Conflicts:
- "Sync conflicts", "No sync is stopped on conflicts.", "A step of this sync stopped half-way. Abort the sync to put the vault back as it was before it.", "Every conflict is resolved.", "Making the merge commit and pushing…"
- "The remote’s 3 commits could not be merged into main by themselves. Nothing was committed or pushed. Resolve each conflict; the sync then goes on." (one: "The remote’s commit could…")
- **"Text conflict"**, "Title conflict", "Other property conflict", "Deleted here, edited on the remote", "Deleted on the remote, edited here", "Deleted on one side", then ": <properties>"
- "Take mine", **"Take theirs"**, "Keep the edited page", "Trash it"
- "this machine’s", "the remote’s", "0 of 1 decided", "⋯ 12 unchanged lines", "Conflict 1 of 2 · Accepted: the remote’s text" / "Rejected: this machine’s text kept" / "Both kept", "Accept", "Reject", "Keep both", "Undo", "Decide every conflict to use the text.", "Use this text"
- "Merge with agent…", "Comment for the agent (optional): how should it merge this conflict?" (several: "these 2 conflicts"), "For example: keep my wording, but take the remote’s new sections.", "Send to agent", "Asked the agent to merge. Each conflict it resolves leaves this list.", "The agent could not be asked."
- "Abort sync…", "Put the vault back as it was before this sync?", "Abort sync", "Keep", "Finish sync", "Close"

The agent prompt is built by `agentMergePrompt` in `git-sync.ts` l.150-175; copy it verbatim. Object and title are JSON-quoted because they are data that may come from the remote.

Sign-in: "Sign in to <host>" or "Sign in to the remote", "Remote", "The server refused that user name and token.", "User name", "Personal access token", "Stored in the system credential store once the sync works.", "Sign in and sync" / "Sign in and fetch".

SSH: "Unlock SSH key <file>", "Key file", "That passphrase was wrong.", "Passphrase", "Unlock and sync", "Kept in memory until Cerbo's background service stops, never written to disk. Loading the key into ssh-agent avoids this question."; "New SSH host <host[:port]>", "<type> key fingerprint", "Trusting it adds the key to ~/.ssh/known_hosts. If the key later changes, Cerbo refuses to connect.", "Trust and sync" / clone / fetch.

Identity: "Git name and email"; "Before the commit (or: sync, migration, first commit), give the name and email Cerbo puts on commits. Anyone who can see the repository sees them."; "The name and email Cerbo puts on commits. Git's own settings, where you have them, come first."; "Save and commit" and so on, "Save".

Credentials: "Git credentials"; "Tokens for git remotes live in the system credential store, one per host. Forget one to sign in again, for example with a new token; the next push or fetch asks for it."; "Token stored", "No token stored", "Forget", "Other host", **"No vault has a remote yet."**, "No credential store is available (<why>): tokens are used for one operation and **not remembered**.", "The credential store could not be read: <why>", "Forgot the credentials for <host>. The next push or fetch asks again.", "No credentials were stored for <host>.", "Done".

Vault history: "Vault history", "Uncommitted changes", "No uncommitted changes.", "View diff", "Opening…", "Discard changes", "Discarding…", "Commits", "No commits yet.", "(no message)", "(untitled)", "Preview", "This commit changed no vault objects.", "Show more", "Loading…", "Discard changes to “X”?", and by case:
- new: "This note was created after the last commit. It will be **moved to the trash**, where it can be restored." → "Move to trash"
- trashed or deleted: "This note will come back as the last commit has it. Changes made to it since then will be lost. This cannot be undone." → "Bring back"
- restored: "The last commit has this note in the trash. It will be moved back there, and changes made to it since then will be lost. This cannot be undone." → "Discard changes"
- else: "The note will go back to the last commit. Its uncommitted changes will be lost. This cannot be undone." → "Discard changes"

Diff: **"Uncommitted changes"** · <title>; "<title> in abc1234 · <subject>"; "Changes in **abc1234** · <subject>"; "· no changes in the text"; "Close diff"; "This file is too large to show its changes."

History tab: "This vault is not in git, so it keeps no history.", "Uncommitted: edited", "No commits have changed this note yet.", "Old → New", "Preview", "Restore", "Restore this version?", "Replace and restore", "Showing the latest 200 commits." Ages: just now, 5 min ago, 3 h ago, yesterday, 4 days ago (under 7), else the date.

### 3.3 Widget names

`<area>-…` families, all to be kept: `toolbar-vault`, `drawer-vault`, `vault-row`, `vault-missing`, `vault-remove`, `vault-selector-{new,remove-missing,show-folder}`, `new-vault-{dialog,name,path,storage,folder,problem,error,submit}`, `clone-vault-dialog`, `clone-{url,url-kind,url-kind-https,url-kind-ssh,url-warning,path,path-problem,storage,folder,name,credentials,username,token,empty-repository,progress,spinner,stage,bar,counts,error,submit,init-confirm}`, `import-vault-dialog`, `import-{source-obsidian,source-tolaria,source-path,mismatch,existing-vault,preview,canvases,canvas-errors,progress,error,run}`, `migration-{dialog,too-old,root-files,git-offer,notices,confirm,error,cancel,migrate,migrate-git}`, `not-fetched-{dialog,text,error,cancel,fetch}`, `folder-rename-{dialog,text,from,to,error,cancel,rename}`, `move-pending{,-from,-to,-error,-finish}`, `vault-info-{dialog,name,rename,rename-input,rename-save,rename-folder,rename-error,path,size,size-bar,size-legend,objects,git,commits,origin,change-remote,no-remote,add-remote,enable-git,git-setup,remote-url,remote-url-kind-https,remote-url-kind-ssh,setup-confirm,setup-cancel,setup-error,remove}`, `git-status{,-count,-fetched}`, `commit-{dialog,status,nothing,vault-info,sync-why,subject,body,draft-note,use-draft,changed,error,cancel,confirm,sync}`, `remote-{notice,notice-count,notice-subjects,later,sync}`, `sync-{outcome,resolve,commit-first}`, `conflicts-{dialog,none,interrupted,all-resolved,asked,error,agent-comment,agent-comment-text,agent-cancel,agent-send,abort,abort-confirm,merge-agent,finish,close}`, `conflict{,-title,-kind,-ours,-theirs}`, `conflict-diff{,-progress,-text,-hidden,-undecided,-use}`, `conflict-place{,-state,-undo,-accept,-reject,-both,-text}`, `git-sign-in-{dialog,title,remote,message,username,token,submit}`, `ssh-passphrase-{dialog,key,wrong,input,cancel,submit}`, `ssh-host-{dialog,name,fingerprint,cancel,trust}`, `git-identity-{dialog,name,email,save}`, `quit-{confirm,cancel}`, `vault-history{,-button,-close,-scroll,-uncommitted,-clean,-object,-file,-diff,-discard,-error,-commits,-no-commits,-list,-commit,-subject,-commit-body,-commit-object,-preview,-more,-discard-confirm,-discard-text,-discard-cancel,-discard-yes}`, `object-row-{open,title}`, `object-diff{,-title,-close,-text,-file,-file-heading,-too-large}`, `diff-removed`, `diff-added`, `history-{panel,no-git,uncommitted,empty,list,entry,body,preview,restore,restore-confirm,restore-cancel,restore-confirm-button}`.

Tests that find things without a name today (`.confirm-modal h3`, `.git-credentials`, `.vault-item-path-tail`) need names in the port: `confirm-dialog`, `git-credentials-dialog`, `vault-row-path`.

### 3.4 State the tests read

GTK has no data attributes. Expose these through a test query interface or the accessible description.

| widget | state |
|---|---|
| `git-status` | changes, ahead, behind, tooltip |
| `commit-dialog` | draft: drafting, drafted, noAgent, timedOut, failed; mode |
| `remote-notice` / `-count` / `sync-outcome` | vault / count / kind: done, conflicts, uncommitted, error |
| `conflicts-dialog` | open (number), stopped |
| `conflict` | object, kind |
| `conflict-diff`, `conflict-place` | places, decided; place, choice: remote, local, both, empty |
| `vault-row`, `folder-rename-dialog`, `move-pending` | vault id |
| `vault-history-object`, `-commit`, `history-entry` | uuid and changes; commit id; expanded |
| `object-diff-file` | path |
| `migration-notices` items, size legend items | kind; part |
| URL kind buttons | on / off |

## 4. E2e scenarios to carry over

Fixtures come from `e2e/session.ts`: a temp root per spec file with XDG dirs, a copy of `test-vault.cerbo`, a wrapper that starts the daemon, and set-up chosen by the spec's file name. The port needs the same: git repository for `vault-git-*` (none for `vault-git-setup`), submodule project for `*submodule*`, unsuffixed vault for `vault-storage`, old-layout copies for `migration/`. Environment hooks: `CERBO_TEST_FETCH_INTERVAL_MS=1000`, `CERBO_TEST_CLONE_PROGRESS_DELAY_MS=700`, `CERBO_SSH_DIR`, `CERBOID_BIN`, `CERBO_TEST_MOCK_EMBEDDER=1`, no `SSH_AUTH_SOCK`, own `HOME` and `GIT_CONFIG_NOSYSTEM=1` for the git specs. `ssh-server.ts` (throwaway sshd on 127.0.0.1) and `vault-git-helpers.ts` do not depend on WebDriver, except the indicator helpers.

Vaults
1. The seeded vault opens and its name is in the toolbar (vault-open)
2. The page list shows "Index" (vault-open)
3. The selector row shows name, full path and tooltip (vault-open)
4. Same-named vaults differ by path; a long path is cut in the middle, the folder name stays whole (vault-open)
5. Without vaults the add-vault prompt shows (empty/empty-state)
6. A missing vault is marked and "Remove missing (1)" is offered (vault-remove)
7. One vault is removed after asking; back in the selector; files kept; the open vault stays open (vault-remove)
8. All missing vaults are removed; the button goes (vault-remove)
9. Removing the last, open vault leaves the empty state and its files (vault-remove, phone block; run it on the desktop size)
10. A folder without `.cerbo` asks for the rename; Cancel leaves it closed and the other vault active (vault-storage)
11. Rename folder moves to `<slug>.cerbo`, updates the registry, opens (vault-storage)
12. New vault in storage as `<slug>.cerbo`; folder hint; README heading is the name (vault-storage)
13. New vault: a chosen folder must end in `.cerbo` (vault-storage)
14. Rename in Vault info changes name, folder, registry, README and keeps the vault open (vault-storage)
15. Show folder is in the selector and the palette; About shows the storage folder (vault-storage)
16. A page made outside is listed and links resolve; renamed: new title; removed: gone and links break (outside-objects)
17. Typing and saving reload no list (outside-objects; needs a counter in place of the patched `invoke`)

Clone
18. Clone registers with the repository's id and opens; name defaults to the folder's (clone-vault)
19. A second copy is refused, names the first folder, leaves nothing (clone-vault)
20. An empty repository asks first; the new vault is uncommitted on `main` (clone-vault)
21. Spinner, then a bar with counts (clone-vault)
22. The URL switch follows and rewrites (clone-vault)
23. Clone over SSH asks to trust the host, shows its fingerprint, writes known_hosts (clone-vault; skipped without sshd)
24. Clone into storage as `<slug>.cerbo` with the naming warning (vault-storage)

Import
25. Opens on Source with Obsidian chosen; no Back; Next enabled (import-vault-dialog)
26. The card switches the app (import-vault-dialog)
27. Folder step named after the app; Next and Enter blocked without a folder (import-vault-dialog)
28. Back keeps the choice (import-vault-dialog)
29. Esc closes; an outside click closes; the next open starts over (import-vault-dialog)
30. New: full import of a small Obsidian folder into a new vault, a mismatch, and a refused repeat. Not covered today because WebDriver cannot drive the picker; it closes tasks 1.3 and 3.2 of the change

Migration
31. The dialog comes before any page; no notices; three buttons (migration/migration-dialog)
32. Cancel changes nothing (migration/migration-dialog)
33. Migrate alone moves the vault, makes no repository, opens (migration/migration-dialog; asks again after a restart)
34. Create repository and migrate: two commits, moves are renames (migration/migration-git)
35. Own repository: "Commit and migrate" fails on a detached HEAD and moves nothing; Migrate works and commits nothing (migration/migration-own-repo)
36. Shared folder: warnings name `notes.txt`, two buttons, the check box gates (migration/migration-shared)
37. Too old: reason, Cancel only, Enter does nothing, vault untouched (migration/migration-too-old)

Submodule
38. Not fetched: dialog, no pages, folder empty (vault-git-submodule)
39. Cancel fetches nothing (vault-git-submodule)
40. Fetch checks out only that submodule on `main`, project unchanged, vault opens (vault-git-submodule)

Vault info and git setup
41. Enable git without a URL: one commit with trigger `init`, no remote, indicator appears (vault-git-setup)
42. URL switch in the setup form; Esc cancels only the edit (vault-git-setup)
43. Add remote syncs at once; result "done" (vault-git-setup)
44. SSH remote asks once to trust the host (vault-git-setup)
45. Encrypted key: passphrase, wrong, right (vault-git-setup)
46. Path, objects, commit count, size bar with legend and accessible label (vault-git-history-info)
47. Git credentials opens from the ⋯ menu, explains the store, closes with Esc (git-credentials)

Commit
48. Indicator: up to date, never fetched, then 1 change (vault-git-commit)
49. Subject at once, no trailers, agent draft, edited, committed; ahead 1 (vault-git-commit)
50. Draft over 30 s: `timedOut`, "Commit only" commits without a body (vault-git-commit)
51. Clean vault: nothing to commit, mode sync, Esc (vault-git-commit)
52. No agent: own text, button label changes with the text (vault-git-commit-no-agent)
53. Changed while open: nothing committed, note shown, text kept, second try commits (vault-git-commit-no-agent)
54. "Commit changes" from the palette (vault-git-commit-no-agent)
55. Exit commit fails without an identity; Cancel keeps running (vault-git-exit)
56. Exit commit with trigger `exit`, then the app ends (vault-git-exit)

Sync
57. Three remote commits are announced newest first; Sync pulls them (vault-git-sync)
58. The same head is not announced twice (vault-git-sync)
59. Push from the indicator (vault-git-sync)
60. Sync with changes opens Commit & sync, which commits, merges, pushes (vault-git-sync)
61. Text conflict: nothing pushed, word diff, abort restores the page exactly (vault-git-sync)
62. Accept, Undo, Keep both, Use this text; merge commit and push (vault-git-sync)
63. Take theirs (vault-git-sync)
64. Merge with agent with a comment; Finish sync (vault-git-sync)
65. LFS server away: merged, "not downloaded" in the page, no change to commit (vault-git-lfs-offline)
66. LFS server back: the next sync downloads and the image shows (vault-git-lfs-offline)

History
67. The button toggles the vault history; HEAD first (vault-git-vault-history)
68. Diff of an uncommitted edit, close returns to the history (vault-git-vault-history)
69. Discard asks; No keeps, Yes reverts file and editor, no commit (vault-git-vault-history)
70. Commits newest first; Preview returns to the opened commit; no Restore; the title opens the object (vault-git-vault-history)
71. Discard a new object: trash, then restore (vault-git-vault-history)
72. Discard a trashed object: it comes back (vault-git-vault-history)
73. History tab lists commits; an entry has body, Preview, Restore (vault-git-history-info)
74. Preview as a word diff with the short id (vault-git-history-info)
75. Restore makes a new commit "Restored from abc1234." (vault-git-history-info)
76. Restore over uncommitted changes asks; Cancel, then confirm (vault-git-history-info)
77. Database: diff of the changed table, Restore of all its files, viewer reloads (vault-git-object-history)
78. Attachment: Restore only (vault-git-object-history)

Narrow window: the phone blocks of clone-vault, vault-storage, vault-git-setup, vault-git-sync, vault-git-history-info, vault-git-vault-history and migration-too-old check that buttons can be reached. Carry one test per dialog at 390 px; drop `enlarge()`, which only simulates Android font scaling.
"Empty trash" in vault-git-vault-history belongs to the trash inventory.

## 5. Hard parts and approach

1. **Conflict review.** Per place: a bar with buttons and a word diff, in one scrolling text with folded context. Use a vertical `gtk::Box` (or `ListBox`) in a `ScrolledWindow`: plain wrapped labels for context, one bar plus one `gtk::Label` with Pango attributes per place. No text editing is needed, so no TextView. Port `conflict-hunks.ts` as a pure module first.
2. **Word diff and large files.** Core has none. `similar` (`TextDiff::from_unicode_words` or a custom tokenizer) is the obvious crate, but its cuts differ from jsdiff: tests expect exactly "desktop" and "laptop" marked, so split into words, spaces and punctuation and merge equal neighbours. For the object diff use a read-only `gtk::TextView` with tags for removed and added (strike-through and underline, not colour alone). Compute off the main loop: two texts may be 256 KiB each.
3. **Questions in the middle of an operation.** Write the ask loop as an async function on the GTK main context: `spawn_blocking` for the call, then `AdwDialog` with a oneshot channel for the answer; dropping the dialog means cancel. The dialog must stack over clone and Vault info: present it on the same parent. Use `adw::PasswordEntryRow`, clear it on submit, and never put the token in a relm4 message that derives Debug (`GitAuth` and `SshAnswer` in core redact themselves; use them).
4. **Gates before opening a vault.** Four checks, each may replace the open by a dialog, and rename, migrate and fetch then open again, the last under another id. Model it as one component with a state enum and a generation number, so a late answer for a vault no longer wanted is dropped.
5. **Watcher and moves.** The watcher must be dropped and the daemon must close the vault before the folder moves, and the daemon connection must live until the move ends. Give one owner (a vault service) the watcher, the active path and a `release()`.
6. **Blocking core.** Git, clone, import, stats and moves block for seconds or minutes. Run them in `relm4::spawn_blocking` and send progress through a `relm4::Sender`. Core's progress callbacks run on the worker thread. Clones cannot be cancelled; keep the dialog locked with `can-close = false`, as today.
7. **Quit with a commit phase.** `close-request` returns `Propagation::Stop`, the dialog runs ask → committing → failed, and only then `app.quit()`. While committing set `can-close = false`. The exit commit needs its own thread, since the main loop must keep drawing. A second close request or session logout during that phase must not start a second commit.
8. **Folder picker in tests.** `gtk::FileDialog` goes through the portal or a native dialog, which AT-SPI tests cannot drive reliably. Put it behind a trait and let a test variable (say `CERBO_TEST_PICK_FOLDER`, honoured only in test builds or with the other `CERBO_TEST_` hooks) answer. This also opens the import steps to e2e.
9. **Test hooks in place of data attributes.** Section 3.4 has states no accessible property carries. Either set accessible descriptions or serve a small test-only D-Bus/socket query. Decide once for all areas.
10. **Path cut in the middle.** `EllipsizeMode::Middle` may cut the folder name. Use two labels as today: head with `EllipsizeMode::End`, tail not shrinking; one accessible label with the full path.
11. **Stacked size bar.** No stock widget. Subclass `gtk::Widget` with `snapshot()` drawing rectangles, role `Img`, label as in 3.2, tooltip by x position through `query-tooltip`. Take the eight colours from the dark and light palette.
12. **Notice cards.** AdwToast cannot hold lists or stay per vault. Use a `gtk::Overlay` child aligned to the bottom end with a box of cards in a `Revealer`; announce with `gtk::Accessible::announce`. The unfinished-move bar likewise is more than an `AdwBanner`.
13. **Esc in layers.** AdwDialog closes on Esc by itself. Where Esc must first leave an inner edit (Vault info rename and URL field, conflict comment and abort question) set `can-close = false` while the inner state is active and handle `close-attempt`.
14. **Long call and daemon link.** A sync may take 600 s. It must not use the pooled connection. The event thread must send into the GTK main context, never touch widgets.
15. **Timers.** 15 s status, 3 s conflict poll, 2 debounces. Tie `glib::timeout_add` sources to the component and drop them with it; stop polling while the window is hidden.
16. **The agent hand-over.** Commit draft and "Merge with agent" need the agent chosen in the Agent tab and its connection state: agree on that interface with the agent area early.

Order that keeps the app usable: open with gates → selector and add/new/remove → indicator, commit, identity → sync, notices, credentials, SSH → conflicts → Vault info → history and diff → clone → migration, fetch, rename, move → import.

## 6. Spec and code differences, and open questions

- `vault_set_active` fails for auto-registered vaults (1.1). Approve on open, or ignore the error?
- Import is not in the selector, a repeat is refused only at Import, and the `.cerbo` rule for a new target is not told (1.5). Follow the spec or the code?
- Add vault names a vault `notes.cerbo` with the suffix; clone strips it. Which one is wanted?
- `page_changed` never reaches the window, so attachments downloaded by an agent's or the CLI's sync may stay "not downloaded" until the next reload (2.4). Fix it in the port?
- The passphrase text speaks of the background service; for a clone, which runs in the app, the passphrase is kept in the app's own process. Move clone to the daemon later, or word it differently?
- "Synced" cards stay until closed. Hide them after some seconds in the port?
- Where does the shared desktop logic of 2.5 live: copied, or in a new crate used by both `src-tauri` and the GTK app?
