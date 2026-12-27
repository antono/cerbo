## Context

All git network work runs in Rust through `git2` (libgit2), in cerboid for the desktop and in-process in the CLI. `git2` is built with `https` only, so libgit2 has no SSH transport, and `check_remote_url` refuses SSH URLs up front (`core/src/git/mod.rs`, mirrored in `src/lib/clone-vault.ts`). Credentials flow through `Credentials::run` (`credentials.rs`): stored token, else ask through a `Prompt`; cerboid has no prompt and answers `auth_required`, the window asks and retries the call with `GitAuth`. LFS (`lfs.rs`) derives its endpoint only from `http(s)` and local URLs.

## Goals / Non-Goals

**Goals:** SSH `origin` for clone, fetch, sync, push and LFS on Linux, macOS and Windows desktop builds and the CLI; same ask-and-retry shape as HTTPS credentials; URL type switch in the UI.

**Non-Goals:** SSH on Android; several remotes; reading `~/.ssh/config` (`Host` aliases, `IdentityFile`, `ProxyJump`); generating keys; storing passphrases on disk; certificates (`@cert-authority`).

## Decisions

### D1. libssh2 through `git2/ssh`, behind a core feature
`core` gets a feature `ssh = ["git2/ssh"]`; `cli`, `cerboid` and `src-tauri` (non-Android targets) enable it. libgit2-sys 0.18 offers only the libssh2 backend (no exec-ssh), vendored by `libssh2-sys` against the vendored OpenSSL already in the build.
*Alternative:* shell out to the system `ssh`/`git` — rejected: the app would depend on an installed git and lose the in-process credential and conflict handling; Windows and sandboxed cerboid differ in what `ssh` they see.
Without the feature `check_remote_url` keeps refusing SSH with "SSH remotes are desktop-only for now".

### D2. Credential callback order
SSH state lives in `AuthTracker` (`AuthTracker::for_url` gives it the port, which libgit2's certificate callback does not pass), so the four network call sites keep their `Option<&BasicAuth>` closures; `Credentials::run` branches to `run_ssh` for SSH URLs. The libgit2 credential callback, for `CredentialType::SSH_KEY`: (1) `Cred::ssh_key_from_agent(user)` while the agent has keys not yet tried, (2) each existing key file `id_ed25519`, `id_ecdsa`, `id_rsa` with `Cred::ssh_key(user, None, path, passphrase)`. libgit2 calls the callback again after each refusal, so `AuthTracker` keeps a cursor over the attempts and stops after the last one with a "no accepted key" error listing what was tried. `USERNAME` requests answer the URL's user or `git`.
An encrypted key file is detected by reading the PEM/OpenSSH header (`ENCRYPTED`, or the OpenSSH `kdfname` not `none`); without a passphrase it is answered with `ssh_passphrase_required { key_path }` through the same prompt path as HTTPS.

### D3. Passphrase and host trust through the existing ask-and-retry
`Prompt` gains two questions with default answers "no" besides user/token: `Passphrase { key_path }` and `TrustHost { host, port, key_type, sha256 }`. CLI: terminal (`rpassword`), or `CERBO_SSH_PASSPHRASE`; unknown host without terminal → refuse. cerboid: no prompt, so it returns error codes `ssh_passphrase_required` and `ssh_host_unknown` with the data above in a new optional `RpcError::data`; the window shows a dialog and repeats the call with `ssh: SshAnswer { passphrase | trust_host }` on `GitSync` / `VaultFetch` (the clone dialog runs in-process and answers the same questions). The retried call trusts the host only if the server presents exactly that fingerprint (no TOCTOU swap). A working passphrase is kept per key path in a process-wide map (`ssh::remember_passphrase`), so cerboid's background fetch can use it; the CLI process ends right after. Not written anywhere, not zeroised.

### D4. known_hosts
`certificate_check` callback with `Cert::as_hostkey()`: parse `~/.ssh/known_hosts` ourselves (plain, `[host]:port`, hashed `|1|salt|hash` with HMAC-SHA1, `@revoked` = refuse, `@cert-authority` ignored). Match → `CertificateCheckStatus::CertificateOk`; mismatch → error `ssh_host_key_changed`; absent → ask (D3). Appending writes one line `host key-type base64` (`[host]:port` for non-22), with a durable write, creating `~/.ssh` (0700) and the file (0600) when missing. libssh2's own known_hosts API is not used, as it does not read hashed entries reliably across versions.

### D5. LFS over SSH
`lfs::endpoint` for an SSH URL opens a libssh2 session. libgit2 does not expose a command channel, so we add the `ssh2` crate (same `libssh2-sys`), reuse D2's key order and D4's host check, run `git-lfs-authenticate <path> <operation>` and parse `{href, header, expires_in}`. The headers replace basic auth for that `Transfer`; nothing is stored. Exit status 127/"command not found" → fall back to `https://<host>/<path>` with HTTPS credentials (spec `vault-git-credentials`, "HTTPS token authentication").

### D6. URL switch in the UI
A `RemoteUrlField.svelte` (input + two-segment toggle built from the shadcn `toggle-group`) used by Vault info and Clone vault. Pure helpers in `src/lib/remote-url.ts`: `remoteKind(url) → 'https' | 'ssh' | null`, `toSsh(url)`, `toHttps(url)`. Typing or pasting sets the switch from `remoteKind`; flipping rewrites through `toSsh`/`toHttps`, which handle `https://host[:port]/path`, `git@host:path`, `ssh://[user@]host[:port]/path` (port and user dropped going to HTTPS, `git@` used going to SSH). An unparseable URL leaves the text alone and only flips the switch. On Android the switch is hidden.

## Risks / Trade-offs

- [libssh2 lacks some key types (e.g. `sk-ed25519` security keys) and newer OpenSSH key formats on old builds] → vendored libssh2 ≥1.11 reads OpenSSH ed25519 keys; unsupported keys are listed as "not supported" in the no-key error; ssh-agent still works for them if the agent can sign.
- [`~/.ssh/config` aliases (`Host gh`) are ignored] → the error for an unresolvable host says Cerbo does not read `~/.ssh/config` and to give the real host name.
- [cerboid started without `SSH_AUTH_SOCK` in its environment] → libssh2 reads the agent socket from the process environment and offers no per-call socket, so cerboid uses its own (inherited from the app that started it); without one, the key files are tried and an encrypted one is asked about.
- [Bigger desktop binary and another C dependency] → accepted; Android build unchanged.
- [Passphrase in daemon memory] → only until exit, never on disk, never in a log or an agent-visible result.

## Migration Plan

No data migration. Existing HTTPS vaults are untouched. Rollback: turning the `ssh` feature off makes SSH `origin`s fail with the desktop-only error; the vault data is unaffected.
