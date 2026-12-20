# Tasks

## 1. Core progress

- [x] 1.1 `CloneProgress` (stage, done, total, bytes; `Serialize`) and an optional callback in `CloneOptions`; transfer and checkout progress from `RepoBuilder::clone` and `checkout_default_branch`; "Connecting" until a total is known, "Registering" at the end. Verify: unit test cloning a local repository records the stages in order with non-decreasing counts.
- [x] 1.2 `smudge_with_progress`: one update per attachment downloaded or copied, with the total; `smudge` unchanged. Verify: unit test with `MockLfs` counts 1..n of n.

## 2. Desktop command

- [x] 2.1 `vault_clone` takes `onProgress: Channel<CloneProgress>`; a throttle (≤ 1 per 100 ms, first of each stage and the last always sent) and `CERBO_TEST_CLONE_PROGRESS_DELAY_MS`. Verify: unit test of the throttle with a fake clock.

## 3. Dialog

- [x] 3.1 Add shadcn `progress` and `spinner` with the CLI (imports rewritten to `#lib/...`). Verify: `bun run check` passes.
- [x] 3.2 `clone-vault.ts`: `progressText`, `percent`, never-backwards merge per stage; `cloneVault` passes a `Channel`. Verify: vitest.
- [x] 3.3 `CloneVaultDialog.svelte`: the progress block in place of "Cloning…"; it starts over when a question is answered and the clone retried. Verify: `bun run check`.

## 4. e2e

- [x] 4.1 `e2e/session.ts` sets `CERBO_TEST_CLONE_PROGRESS_DELAY_MS` for `clone-vault` specs; `clone-vault.e2e.ts` sees a spinner stage, then a bar with counts (attachments: core tests, the fixture has none), on desktop and phone (`expectOnScreen` for the progress block; `enlarge()` + `expectReachable()`). Verify: the spec passes on both sizes.
