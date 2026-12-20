## 1. Build with SSH

- [x] 1.1 Add the `ssh` feature to `core/Cargo.toml` (`git2/ssh`, `dep:ssh2`), enable it in `cli`, `cerboid` and `src-tauri` for non-Android targets; add `openssh` (test sshd) to the devshell. Verify: `nix build .#cerbo .#cerbo-desktop` succeeds and the Android build config does not pull `libssh2-sys`.
- [x] 1.2 Regenerate nothing JS-side; if `Cargo.lock` changes, check the nix cargo hash. Verify: `nix flake check` (or the project's build checks) passes.

## 2. URL checks

- [x] 2.1 `check_remote_url`: accept `user@host:path` and `ssh://[user@]host[:port]/path` with the `ssh` feature, refuse them without it ("desktop-only for now"); keep refusing userinfo in `https://`. Unit tests in `core/src/git/mod.rs` for both feature states. Verify: `cargo test -p cerbo-core git::` passes.
- [x] 2.2 `src/lib/remote-url.ts`: `remoteKind`, `toSsh`, `toHttps` with vitest cases for every form in design D6; `clone-vault.ts` stops refusing SSH on desktop. Verify: `bun test src/lib/remote-url.test.ts src/lib/clone-vault*.test.ts` passes.

## 3. SSH authentication and host keys

- [x] 3.1 `known_hosts` reader/writer (in `core/src/git/ssh.rs`): plain, `[host]:port`, hashed, `@revoked`; append with a durable write and 0600/0700 modes. Unit tests with fixture files. Verify: `cargo test -p cerbo-core known_hosts` passes.
- [x] 3.2 SSH credential callback in `credentials.rs` (agent, then key files; encrypted-key detection; user from URL or `git`) and the `certificate_check` callback, wired into clone, fetch, push and init. Verify: an integration test in `core/tests/` starts a throwaway `sshd` on a free port with a bare repo and clones, pushes and fetches over `ssh://` with an unencrypted key; skipped with a message when `sshd` is not on PATH.
- [x] 3.3 `Prompt` questions `Passphrase` and `TrustHost`; CLI terminal prompts and `CERBO_SSH_PASSPHRASE`; refuse an unknown host without a terminal. Verify: integration tests for encrypted key with env passphrase, unknown host refused headless, changed host key refused.

## 4. LFS over SSH

- [x] 4.1 `lfs::endpoint` for SSH remotes: `git-lfs-authenticate` over `ssh2`, headers into `Transfer`, HTTPS fallback when the command is missing. Verify: unit test parsing the JSON answer; integration test with the test sshd whose `git-lfs-authenticate` is a script pointing at the existing test LFS server, syncing an attachment.

## 5. Daemon and RPC

- [x] 5.1 `core/src/rpc`: `SshAnswer { passphrase, trust_host }` on `GitSync`/`VaultFetch`, `RpcError::data`; error codes `ssh_passphrase_required`, `ssh_host_unknown` (a changed key is a plain failure); cerboid keeps working passphrases in memory and skips background fetch that would need asking. Verify: `cargo test -p cerboid` with tests for each error code and the cached passphrase.
- [x] 5.2 Agent-visible results never contain key paths' contents, passphrases or LFS tokens. Verify: a cerboid test syncing over SSH as an agent and checking the result text.

## 6. Desktop UI

- [x] 6.1 Add shadcn `toggle-group` with the CLI (imports rewritten to `#lib/...`); `RemoteUrlField.svelte` used in `VaultInfoDialog.svelte` and `CloneVaultDialog.svelte`; hidden on Android. Verify: `bun run check` passes.
- [x] 6.2 Passphrase dialog and host-key dialog (fingerprint shown) on the `ssh_*` error codes, retrying the call like `GitSignInDialog`. Verify: vitest for the ask-and-retry helpers in `src/lib/git-auth*.test.ts`.
- [x] 6.3 e2e `vault-git-setup.e2e.ts` and `clone-vault.e2e.ts`: paste sets the switch, flipping rewrites the URL, SSH remote set and synced against the test sshd with the host-key dialog; desktop and phone (`asPhone()`, `expectOnScreen()` for the switch and dialog buttons, `enlarge()` + `expectReachable()` for both new dialogs). Verify: both specs pass.

## 7. CLI docs

- [x] 7.1 Man page `cli/man/cerbo.md`: SSH URLs for `git remote`, `git init --remote`, `vault clone`; keys, `known_hosts`, `CERBO_SSH_PASSPHRASE`; desktop-only note. Verify: `nix build .#cerbo` builds the man page and `man ./result/share/man/man1/cerbo.1` shows the section.
