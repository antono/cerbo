# Design: Codex and Antigravity agents over ACP

## Context

`cerboid` runs agent CLIs as ACP processes (design D11 of `add-cerboid-daemon`):
the registry finds a binary, `sandbox::plan` builds the bubblewrap launch, and
the session manager drives `initialize`, `session/new` and `session/prompt`.
Today `AgentKind` has `Opencode`, `Claude` and `Agilo`.

Two more ACP agents are available on this machine and in `llm-agents.nix`:

- **Codex** through `codex-acp` (package `llm-agents.nix#codex-acp`, also in
  nixpkgs). It is the ACP adapter around the Codex CLI / app-server:
  https://github.com/agentclientprotocol/codex-acp (formerly
  `zed-industries/codex-acp`, now archived in favour of
  `agentclientprotocol/codex-acp`). The adapter launches Codex itself and
  reads `$CODEX_HOME/auth.json` (default `~/.codex/auth.json`). The installed
  Codex CLI is signed in there.
- **Antigravity** through the official Antigravity CLI's `agy acp` command
  (`llm-agents.nix#antigravity-cli`, `programs.antigravity-cli` on this host):
  https://antigravity.google/docs/cli/acp/. The CLI shares the login of
  interactive `agy`, stored in the OS credential store on Linux under Secret
  Service attributes `service=gemini`, `username=antigravity` (the secret is
  a JSON object with a `token` field). Its fallback file storage is
  `~/.gemini/antigravity-cli/antigravity-oauth-token`, and
  `AGY_CLI_FORCE_FILE_TOKEN_STORAGE=1` makes `agy acp` use that file. The
  separate nixpkgs `antigravity-acp` package (`agy_acp_server`) is not used.

Local verification:

- `agy acp` answers `initialize` with protocol 1 and auth methods; with no
  credentials `session/new` returns `-32000 Authentication required`. With a
  copy of the keyring secret at
  `$HOME/.gemini/antigravity-cli/antigravity-oauth-token` and
  `AGY_CLI_FORCE_FILE_TOKEN_STORAGE=1`, `session/new` succeeds after the
  background silent sign-in finishes.
- Codex CLI 0.177.4 is installed; `codex-acp` is available as
  `nixpkgs#codex-acp` / `llm-agents.nix#codex-acp`.

## Goals / Non-Goals

**Goals:**

- Add `codex` and `antigravity` as first-class agent kinds across daemon,
  CLI and desktop with the same session, sandbox and approval machinery.
- Make both usable with the logins the person already has from their shells.
- Keep the host's login stores out of the sandbox except the single credential
  file each agent needs, and keep them private from host file tools.

**Non-Goals:**

- Signing in from Cerbo or showing an OAuth/settings form for these agents.
- Sharing the user's own Codex/Antigravity MCP servers or config files; the
  session gets the `cerbo` server and nothing else from the host's config.
- Restricting Codex's or Antigravity's built-in file tools in their own
  configuration; the read-only vault bind, the empty host home and the
  permission requests are the boundary, as for the other external agents.
- Protocol changes beyond the two new `AgentKind` variants; no version bump
  (same precedent as adding `Agilo`).

## Decisions

### D1: Registry commands, names and login paths

| kind | `AgentKind` wire | command | login |
| --- | --- | --- | --- |
| Codex | `codex` | `codex-acp` (no args) | `$CODEX_HOME/auth.json`, else `~/.codex/auth.json` |
| Antigravity | `antigravity` | `agy acp` | `~/.gemini/antigravity-cli/antigravity-oauth-token`, else OS credential store (`gemini` / `antigravity`) |

`HostEnv` gains `codex_home: Option<PathBuf>` from `CODEX_HOME` (non-empty),
with `codex_dir()` falling back to `$HOME/.codex`. `detect_in` treats Antigravity
as logged in from the token file or, when the host check is enabled, from a
present keyring entry; tests default the keyring check off so they never
touch the developer's Secret Service. `AgentSection` gains `codex` and
`antigravity` absolute-path overrides in `agents.toml`.

### D2: Codex login stays a bind

Codex is like Claude Code: its login is one file. The registry resolves
`~/.codex/auth.json` (or `$CODEX_HOME/auth.json`); the session passes it as
`SessionSpec::login_file`, `sandbox::login_inside` maps it to
`~/.codex/auth.json` inside the agent home, and `prepare_home` creates the
`.codex` directory. `sandbox::agent_env` sets `CODEX_HOME` to the agent home's
`.codex` so Codex writes its own state there, not in the sandbox root.

### D3: Antigravity token hand-off through file token storage

The sandbox has no D-Bus/Secret Service, so `agy acp` must read a file.

- If the host token file exists, use it as `login_file` (bind-mounted
  writable in bwrap, symlinked in `sandbox = "none"`). Token refreshes then
  update the host file as the CLI expects.
- Otherwise, if the OS credential store has the Antigravity entry, session
  creation reads the secret bytes and writes them to the agent home's
  `.gemini/antigravity-cli/antigravity-oauth-token` (mode 0600) when missing
  or older than the stored token (compare the JSON `token.expiry` when both
  parse; keep the newer file so a token refreshed inside the sandbox is not
  clobbered). The secret is never logged, shown in errors or sent to the web
  view.
- `sandbox::agent_env` sets `AGY_CLI_FORCE_FILE_TOKEN_STORAGE=1` and
  `AGY_CLI_DISABLE_AUTO_UPDATE=1` for Antigravity sessions;
  `login_inside` maps the host token file to
  `~/.gemini/antigravity-cli/antigravity-oauth-token`.
- The keyring read lives in core beside the existing git-credential keyring
  store (same `keyring-core` and `zbus-secret-service-keyring-store`), exposed
  as a small `read_secret(service, user)` helper; no new crate dependency.
- `cerboid/src/antigravity_auth.rs` holds the file/expiry logic and is unit
  tested with a fake reader. Session creation runs it in `spawn_blocking`
  like OpenCode's login preparation.

### D4: Login stores are private

`private_agent_login_paths` in `server.rs` also protects `$CODEX_HOME` (or
`~/.codex`) and `~/.gemini/antigravity-cli` from host file tools, and the
session `protected_dirs` loop includes both kinds so a vault cannot be placed
in or around those directories. The sandbox still binds only the single login
file / writes only the single token file.

### D5: No host MCP config sharing for the new agents

`core/src/agent_mcp.rs::discover` returns no servers for Codex and
Antigravity, like Agilo: the session passes only the `cerbo` MCP server. The
user's own Codex `config.toml` / Antigravity `mcp_config.json` are not read
or bound, so vault configuration cannot inject tools either. A future change
can add their host servers to the switch list.

### D6: UI, CLI and docs

Frontend `AgentKind` union, `AGENT_LABELS` (`Codex`, `Antigravity`),
`AGENT_COMMANDS` (`codex-acp`, `agy`), `AGENT_LOGIN_HINTS` (`codex login`,
`agy`), pickers and `savedAgent()` accept the new values. CLI `AgentArg`
gains `Codex` and `Antigravity`; `cli/man/cerbo.md` documents them and the
sign-in behavior.

## Risks / Trade-offs

- [Antigravity refresh-token divergence] → When seeded from keyring, token
  refreshes in the agent home do not update the host keyring. Keeping the
  newer agent-home file avoids overwriting a refreshed token; if the host
  side logs out and logs in again, the newer home token wins only if its
  expiry is newer. Documented limitation; deleting the agent home's token
  file picks up the host login again.
- [Secret Service unavailable or locked] → `logged_in` falls back to the token
  file and session start reports "not signed in" rather than hanging; the
  keyring read has a bounded error path and no secret in messages.
- [Codex adapter missing while Codex CLI present] → `codex-acp` is its own
  binary; the registry says it was not found and the person installs the
  adapter (`nixpkgs#codex-acp` / `llm-agents.nix#codex-acp`), same as Claude's
  adapter.
- [Antigravity keyring entry attribute names are not a public contract] → the
  secret file fallback and `GEMINI_API_KEY` (host env, not required) keep the
  agent usable if the CLI changes its store; the read is isolated in one
  helper.

## Testing

- Unit: registry commands/login paths/options for both agents; keyring-safe
  defaults; antigravity file/expiry seeding; sandbox home/env/login path and
  host-share branches; private login paths.
- Integration: scripted `codex-acp` and `agy` stand-ins (with token hand-off
  and sandboxed/unsandboxed sessions), AgentList entries, login failure hints.
- CLI: `--agent codex|antigravity` parsing and failure path; man page text.
- Frontend: labels/commands/hints/pickAgent/savedAgent tests.
- Optional ignored real-agent smoke checks for `codex-acp` and `agy acp`
  under bubblewrap with the person's real logins.
