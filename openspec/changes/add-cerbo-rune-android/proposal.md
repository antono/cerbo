# Add cerbo-rune for Android

## Why

`cerbo-rune` fits a phone and works with fingers (change `make-cerbo-rune-touch-friendly`), and its crates type-check for Android, but there is no app to install: it expects a `cerboid` program beside it, folders the person can choose, and a window with a close button.

## What Changes

- A new crate `cerbo-rune-android` turns the client into an Android library, and a script packs it into an APK for 64-bit ARM phones, without Gradle.
- The daemon runs inside the app, as in the Tauri app on Android. Agilo is the only agent there.
- Config, cache and vaults live in the storage of the app; https remotes use the certificates of the system and their passwords are kept by Android's key store.
- On a phone the client hides what needs folders of other programs or a window: adding and importing a folder, choosing one for a vault, files outside the vault for the agent, the file manager, quitting.
- Files are picked with Android's own picker, and a file of a vault goes to another app through the share sheet.
- What is typed is saved when the app goes to the background.

## Capabilities

### New Capabilities

- `rune-android`: the Rune client as an Android app.

### Modified Capabilities

None.

## Impact

- `cerbruno/`: the new crate `crates/android`, a `mobile` start option in the shell, and its use in `vaults`, `agent`, `data` and `read`.
- `nix/android-shell.nix` gets `kotlinc`; `nix/pkgs.nix` gets `cerboid` among the sources of `cerbo-rune`, which cargo reads to resolve the workspace.
- The Tauri app for Android stays as it is. Both can be installed side by side; they do not share vaults, except through git.
- Not in this change: notifications, semantic search on the phone, a store listing.
