## 1. Commit dialog

- [x] 1.1 Remove the Trailers field and its `.trailers` style from `src/lib/CommitDialog.svelte`; update the doc comments in `CommitDialog.svelte` and `src/lib/git-commit.ts`. Verify: `bun run check` and `bun test src/lib/git-commit.test.ts` pass.
- [x] 1.2 In `e2e/specs/vault/vault-git-commit.e2e.ts` and `vault-git-commit-no-agent.e2e.ts` (desktop and phone, `enlarge()` + `expectReachable()`) assert that `commit-trailers` is absent and the made commit still has its `Cerbo-Object` trailer, on desktop and phone. Verify: `vault-git-commit.e2e.ts` passes.
