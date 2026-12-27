# Design

## Context

The desktop and Android apps clone in the app process (`vault_clone` in
`src-tauri/src/git.rs`, `#[tauri::command(async)]`), through
`cerbo_core::git::clone::clone_vault` / `clone_vault_to_storage`. A clone is
three steps today, none of which reports anything: libgit2's
`RepoBuilder::clone` (fetch and checkout), Cerbo's own `checkout_default_branch`
when the remote HEAD names a missing branch, and `VaultRepo::smudge`, which
downloads the attachments' LFS objects. The dialog only shows "Cloning…".

## Goals / Non-Goals

**Goals:**

- One progress stream per clone, from all three steps plus registering the
  vault, ordered and throttled.
- A determinate bar when a total is known, a spinner when not.
- Testable in e2e, where a local clone takes milliseconds.

**Non-Goals:**

- Cancelling a clone (libgit2 allows it by returning `false` from the
  transfer callback; left for a later change).
- Progress for Sync, Fetch or the CLI.
- Time estimates.

## Decisions

### D1. Progress sources in core

```
RepoBuilder::clone ──► transfer_progress ──► Receiving (received/total objects, bytes)
                                         └─► Resolving (indexed/total deltas)
                   ──► CheckoutBuilder::progress ──► Checking out (done/total files)
checkout_default_branch ─► CheckoutBuilder::progress ─► Checking out
smudge / Transfer::download ─► per object ─► Downloading attachments (done/total, bytes)
clone_vault (registry) ─► Registering (no total)
```

```mermaid
flowchart LR
  A[Connecting] --> B[Receiving] --> C[Resolving] --> D[Checking out] --> E[Downloading attachments] --> F[Registering]
```

`core::git::clone` takes an optional `&dyn Fn(CloneProgress)` in
`CloneOptions`. `CloneProgress { stage, done, total: Option<u64>, bytes:
Option<u64> }` is `Serialize`. The stage is "Connecting" until the first
transfer callback gives a total. `smudge` gains an optional per-object callback
(`smudge_with_progress`); `smudge` keeps its signature for Sync.

Sources: git2 [`RemoteCallbacks::transfer_progress`](https://docs.rs/git2/0.21.0/git2/struct.RemoteCallbacks.html#method.transfer_progress),
[`Progress`](https://docs.rs/git2/0.21.0/git2/struct.Progress.html)
(`received_objects`, `total_objects`, `indexed_deltas`, `total_deltas`,
`received_bytes`), [`CheckoutBuilder::progress`](https://docs.rs/git2/0.21.0/git2/build/struct.CheckoutBuilder.html#method.progress),
all present in the locked git2 0.21.0.

Alternative: parse the server's sideband text ("Receiving objects: 10%").
Rejected: localised, server-dependent, and absent for local remotes.

### D2. To the window through a Tauri channel, throttled

`vault_clone` takes an `onProgress: tauri::ipc::Channel<CloneProgress>`
argument and sends to it. A throttle in `src-tauri` sends at most one update
per 100 ms, always the first of a new stage and the last one. Tauri's docs
recommend channels over events for ordered, frequent data such as download
progress ([Calling the Frontend from Rust — Channels](https://v2.tauri.app/develop/calling-frontend/#channels));
a channel belongs to one call, so two windows never see each other's clone.
Channels are unbounded and have no built-in throttle, hence our own.

Alternative: `app.emit("vault-clone-progress")` as vault import does. Rejected:
global to all windows, and the events system is not meant for frequent data.

### D3. The view

The dialog's busy state becomes a progress block: the stage name, a shadcn
[Progress](https://shadcn-svelte.com/docs/components/progress) bar with the
counts under it when `total` is known, else a shadcn
[Spinner](https://shadcn-svelte.com/docs/components/spinner) beside the stage
name. Bytes are shown as KiB/MiB. Per stage the shown `done` never decreases
(the throttle and libgit2 can report out of order around stage changes). Both
components are added with the shadcn-svelte CLI, imports rewritten to `#lib`.
Pure formatting (`progressText`, `percent`) lives in `clone-vault.ts` for
vitest.

### D4. Seeing it in e2e

A local clone ends before WebDriver can look. `CERBO_TEST_CLONE_PROGRESS_DELAY_MS`
(read by `src-tauri` like `CERBO_TEST_FETCH_INTERVAL_MS` is by cerboid) makes
the throttle sleep after the first update of each stage, so the spec can see
each stage; a sleep per update would make a clone of many objects crawl.
The fixture repository has no LFS attachments (it is pushed with the git
program), so e2e sees connecting, receiving and checking out; the
attachments stage is covered by the core tests.
The e2e session sets it only for `clone-vault` specs.

## Risks / Trade-offs

- [Checkout and smudge totals unknown until they start] → spinner until the
  first callback gives one, per D3.
- [A remote that sends no totals (dumb HTTP)] → the stage stays a spinner;
  the bytes received still count up.
- [Test hook in a release binary] → read only from the environment, sleeps
  only, changes no result; named `CERBO_TEST_*` like the existing hooks.
