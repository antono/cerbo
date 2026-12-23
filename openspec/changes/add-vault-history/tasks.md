## 1. Core and daemon

- [x] 1.1 `core::git`: an object's text files in HEAD against the working tree (live or in the trash); find out how `git_status` reports an object absent from HEAD that lies in the trash; tests
- [x] 1.2 `Call::GitObjectVersions.commit` optional; `Call::GitDiscard` (a person's call, not for agents); protocol 24
- [x] 1.3 Daemon: split `git_restore` into "bring the object to a commit's state" and "commit"; `git_discard` on top of the first, by the table of design D6; refusals
- [x] 1.4 Daemon tests: edit, rename, added table, new object to trash, trashed object back, only that object, agent refused, conflicts refused

- [x] 1.5 `core::trash`: `kind` and `entry` in the list; `empty` (only recognised entries); tests, with a trash of 137 entries for timing
- [x] 1.6 `Call::TrashEmpty` (a person's call, not for agents, refused during conflicts); daemon handler and tests: removed count, live objects untouched, agent refused, `git_status` lists the objects as deleted

## 2. Desktop

- [x] 2.1 Tauri commands: `git_object_versions` with an optional commit, `git_show`, `git_discard`
- [x] 2.2 `app.mainView` and `app.historyCommit`; a diff over the history; main area precedence in `+page.svelte`; opening an object closes the view
- [x] 2.3 History button (`HistoryButton.svelte`) in `WindowToolbar.svelte` next to the git indicator, git-backed vaults only
- [x] 2.4 `VaultHistory.svelte`: uncommitted objects and files from `gitState.status`, View diff, Discard changes
- [x] 2.5 Discard: confirmation dialog (shared widget classes), cancel the pending save, reload the open object, refresh the status, say a failure
- [x] 2.6 Commits: `git_log` 50 at a time with "Show more", reload on a new `head`; an opened commit with its objects from `git_show`, Preview, title opens the object
- [x] 2.7 Pure helpers (row labels, which rows get View diff, the confirmation's text) with vitest
- [x] 2.8 The view's rows and the confirmation in the design system catalog, both themes

- [x] 2.9 Tauri commands `trash_list`, `trash_restore`, `trash_empty`; `trash.svelte.ts` with its refresh
- [x] 2.10 `TrashIndicator.svelte` in the toolbar after the History button: icon, count, tooltip; exclusive with the vault history
- [x] 2.11 `TrashView.svelte`: the list, Restore (newest copy only), Empty trash with its confirmation, the empty state, failures
- [x] 2.12 The trash button, rows and confirmation in the design system catalog, both themes

## 3. e2e and checks

- [x] 3.1 e2e desktop: open and close; View diff shows del/ins and returns to the history; discard an edit, a new object, a trashed object; cancel; commits newest first; opened commit, Preview, open an object
- [x] 3.2 e2e phone (`e2e/specs/phone.ts`): the button and the rows' buttons on screen, the view scrolls to its end, the confirmation enlarged still reaches its buttons
- [x] 3.3 e2e desktop, trash: the count after a delete; the list newest first; Restore brings the object back to the tree; Empty trash with cancel and yes; a discarded new object shows in the trash
- [x] 3.4 e2e phone, trash: the button and count on screen, the list scrolls to its end, Restore reachable, the confirmation enlarged still reaches its buttons
- [x] 3.5 `nix build .#cerbo .#cerbo-desktop`, cargo tests, vitest, svelte-check
- [x] 3.6 `openspec validate add-vault-history`
