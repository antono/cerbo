# Proposal

## Why

The toolbar is crowded and part of it does not earn its place, most of all on
a phone:

- The page path and title never fit on a phone, and the tree already shows
  where the page is.
- The search field is wide, but all it does is open the search dialog.
- "fetched 5 min ago" next to the git icon takes room for a detail.
- The Sync button repeats the git icon. With uncommitted changes it shows a
  "Commit first" notice instead of the commit form, and the person has to
  guess why.
- "+" sits at the far right, away from the tree it adds to.
- Vault info is a list of label/value rows under a shouting "VAULT INFO"
  header. "Size on disk" gives four numbers but not what takes the space.

## What Changes

- **BREAKING** (UI): the page path, page title and object type leave the
  toolbar. The page menu (Rename, Move, Copy link, Reveal in tree, Delete)
  becomes the top section of the ⋯ menu. The unsaved-changes dot moves onto
  the ⋯ button. The window title (`document.title`) names the open page and
  the vault.
- The search field becomes a magnifier icon button in every layout.
- The git indicator shows the icon, the change count and ↑/↓ only. When the
  last fetch was stays in its tooltip and in the git dialog.
- **BREAKING** (UI): the Sync button is removed, and so is the "Sync" entry
  in ⋯. It stays in command mode. A click on the git indicator opens one
  **Commit & sync** dialog:
  - It shows the status: changes, ↑/↓, and the last fetch.
  - With changes and a remote, the main button is "Commit & sync". A line
    says why: sync moves commits only, so the changes are committed first.
    "Commit only" is the second button.
  - With no changes and a remote, the dialog offers Sync.
  - Without a remote, it commits, and points to Vault info to add one.
- Sync started anywhere else (command mode, the remote-changes notice) on
  a vault with uncommitted changes opens that dialog instead of a
  "Commit first" notice.
- "+" (New…) moves to the left, after the page tree toggle.
- Vault info gets a new layout:
  - The header holds the vault name and path, in normal case.
  - "Size on disk" becomes one stacked bar with a legend: page text,
    metadata, databases and views, attachments, trash, git history,
    Git LFS, and other.
  - Object counts become a compact row of chips.

## Capabilities

### New Capabilities
- `vault-info`: what the Vault info dialog shows, including the size
  breakdown.

### Modified Capabilities
- `desktop-window-toolbar`: control order, no page path, search icon, page
  menu in ⋯, save dot on ⋯.
- `vault-git`: the git indicator opens the Commit & sync dialog. Sync with
  uncommitted changes opens the commit form.

## Impact

- Frontend: `WindowToolbar.svelte`, `GitStatusIndicator.svelte`,
  `GitSyncButton.svelte` (removed), `CommitDialog.svelte`,
  `RemoteChangesNotice.svelte`, `git-sync.svelte.ts`, `git-status.ts`,
  `actions.ts`, `VaultInfoDialog.svelte`, `vault-info.ts`.
- Core: `vault_stats.rs` adds the size breakdown fields. Old fields stay.
- e2e specs that read the toolbar title read `document.title` instead.
- No CLI or RPC changes.
