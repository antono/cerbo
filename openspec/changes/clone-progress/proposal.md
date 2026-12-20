# Proposal

## Why

"Add vault from git" shows only the word "Cloning…" while it works. A vault
with many pages or large attachments takes minutes to clone, and nothing on
screen says whether it is still working, how far it got or what it waits for.
People cancel or restart a clone that was fine.

## What Changes

- The clone dialog shows the clone's progress while it runs: a stage
  ("Connecting", "Receiving", "Resolving", "Checking out", "Downloading
  attachments", "Registering") with a progress bar and counts (objects and
  bytes received, files checked out, attachments downloaded) whenever the
  total is known, and a spinner while it is not (connecting, signing in,
  waiting for the server).
- The progress comes from the clone as it happens (git's transfer and checkout
  progress, the attachment downloads), at most a few updates a second.
- The same on a phone (Android clones into Cerbo's storage with the same
  dialog).

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `vault-git`: a new requirement "Clone progress" for the clone dialog.

## Non-goals

- Cancelling a clone that runs (a later change; the dialog stays as it is
  while it works).
- Progress in the CLI (`cerbo vault clone`) or for Sync and Fetch.
- An estimate of the time left.

## Impact

- `core/src/git/clone.rs`, `core/src/git/push.rs` (attachment download): an
  optional progress callback.
- `src-tauri/src/git.rs` (`vault_clone`): sends progress events to the window.
- `src/lib/CloneVaultDialog.svelte`, `src/lib/clone-vault.ts`: the progress
  view; a shadcn `progress` component.
- e2e `clone-vault.e2e.ts` on desktop and phone.
