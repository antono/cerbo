# Tasks

- [x] 1.1 `remote_notification.rs`: stable id per vault, show/update and withdraw on Linux and through the plugin elsewhere. Verify: unit test of the id; ignored test against a notification service (same server id after an update).
- [x] 1.2 `git_remote_notification` takes the vault id and withdraws when focused; `git_clear_remote_notification`. Verify: the crate builds.
- [x] 1.3 `git-sync.svelte.ts` passes the vault id and withdraws after Sync and Later. Verify: `bun run check`, vitest.
- [x] 1.4 The Android target compiles. Verify: Android build.
- [x] 1.5 The remote-changes e2e spec still passes on both sizes.
