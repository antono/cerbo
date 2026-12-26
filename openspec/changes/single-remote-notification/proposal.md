# Proposal

## Why

Every new remote head shows another OS notification, on the desktop and on
Android. A vault that several devices push to fills the notification list with
outdated commit counts; only the last one is true.

## What Changes

- A vault has at most one OS notification of remote changes. A newer remote
  head updates it in place with the latest count and subjects.
- It is withdrawn when it stops being true or needed: after a sync, after
  "Later", and when a newer head arrives while the window is focused (the
  in-app notice shows that one).

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `vault-git`: a new requirement "One OS notification of remote changes per
  vault".

## Non-goals

- One notification for all vaults together: each names its vault and count.
- Replacing a notification left by an earlier run of the desktop app.
- Withdrawing it after a sync run by the CLI or an agent.

## Impact

- `src-tauri/src/remote_notification.rs` (new), `git_sync.rs`, `lib.rs`;
  `notify-rust` as a direct Linux dependency (already in the lock file).
- `src/lib/git-sync.svelte.ts`.
