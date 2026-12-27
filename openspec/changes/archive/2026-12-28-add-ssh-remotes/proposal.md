## Why

Cerbo refuses SSH remotes: a vault syncs only over HTTPS with a personal access token. Many people already push to their forge over SSH with a key in `~/.ssh` or in ssh-agent, and want the vault to use the same remote and the same key instead of creating a token for it.

## What Changes

- On the desktop (app, `cerbo` CLI, cerboid), a vault's `origin` may be an SSH URL (`git@host:owner/repo.git` or `ssh://[user@]host[:port]/path`). Clone, fetch, sync and push work over it, like over HTTPS.
- SSH keys come from ssh-agent first, then from the standard key files in `~/.ssh` (`id_ed25519`, `id_ecdsa`, `id_rsa`). A key with a passphrase is asked for in a dialog (desktop) or on the terminal (CLI). Cerbo never writes keys or passphrases anywhere.
- The server's host key is checked against `~/.ssh/known_hosts`. An unknown host is shown with its fingerprint and asked about; on yes Cerbo adds it to `known_hosts`. A changed host key is refused.
- Attachments (Git LFS) over an SSH remote use `git-lfs-authenticate` over SSH, as git-lfs does, to get the LFS endpoint and a short-lived token.
- The remote URL fields (Vault info, Clone vault) get a small HTTPS / SSH switch. The type is detected from the pasted URL; flipping the switch rewrites the URL to the other form (`https://host/owner/repo.git` ↔ `git@host:owner/repo.git`).
- **BREAKING (behaviour):** SSH URLs are no longer refused on the desktop. Android keeps refusing them, with an error that says SSH is desktop-only for now.
- One remote (`origin`) only; several remotes are out of scope.

## Capabilities

### Modified Capabilities
- `vault-git`: "Set the remote", "Git setup in Vault info" and "Add a vault by cloning" accept SSH URLs on the desktop and get the HTTPS / SSH switch.
- `vault-git-credentials`: new requirements for SSH key authentication, passphrase prompts and host-key checking.
- `vault-git-lfs`: "LFS transfer" also over SSH remotes through `git-lfs-authenticate`.

## Impact

- `core/Cargo.toml`: a `ssh` feature enabling `git2/ssh` (vendored libssh2), on for `cli`, `cerboid` and the desktop build, off for Android.
- `core/src/git/`: `mod.rs` (`check_remote_url`), `credentials.rs` (SSH credential callback, passphrase prompt, host-key check), `lfs.rs` (SSH endpoint via `git-lfs-authenticate`), `remote.rs`, `clone.rs`, `fetch.rs`, `push.rs`, `init.rs`.
- RPC (`core/src/rpc`, `cerboid/src/ops.rs`): new error codes `ssh_passphrase_required`, `ssh_host_unknown`; `GitAuth` carries a passphrase or a trusted host fingerprint.
- Frontend: a `RemoteUrlField` component with the switch (Vault info, Clone vault), a passphrase dialog, a host-key dialog; `src/lib/clone-vault.ts`, `src/lib/git-auth*.ts`.
- CLI: `cerbo git remote`, `cerbo vault clone`, `cerbo git init --remote` accept SSH URLs; man page `cli/man/cerbo.md`.
- Nix: libssh2 is vendored by `libssh2-sys`; check the desktop and CLI builds.
- The `vault-git*` capabilities are still in the unarchived change `add-vault-git`; archive that change first.
