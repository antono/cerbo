# Proposal: Codex and Antigravity agents over ACP

## Why

The agent panel knows only OpenCode, Claude Code and Cerbo's built-in Agilo,
so people who already use Codex or Google Antigravity in a terminal cannot
pick them for a vault. Both ship ACP servers (`codex-acp` and `agy acp`) and
need only a registry entry, a login hand-off and a sandbox launch to work like
the other agents.

## What Changes

- New agent kinds **Codex** (`codex-acp`) and **Antigravity** (`agy acp`) in
  the daemon protocol, the registry, the sandbox and the session code, found
  on `PATH` or at `[agent] codex` / `[agent] antigravity` in `agents.toml`.
- Codex counts as signed in when `$CODEX_HOME/auth.json` (default
  `~/.codex/auth.json`) exists. Its auth file is bound into the sandbox as
  before; `CODEX_HOME` points at the agent home's `.codex`.
- Antigravity counts as signed in when its token file
  `~/.gemini/antigravity-cli/antigravity-oauth-token` exists or the OS
  credential store has its entry (Secret Service service `gemini`, account
  `antigravity`). When the host has only the credential-store login, session
  start copies that token into the agent home's token file (mode 0600) before
  launching, and sets `AGY_CLI_FORCE_FILE_TOKEN_STORAGE=1` so the sandboxed
  CLI reads the file instead of the host's keyring.
- The vault's read-only bind, the session socket and permission handling stay
  the boundary for both agents; files of their own login stores are private
  from host file tools and from vault placement.
- Desktop: both agents in the picker, labels, install commands, sign-in hints
  and the remembered agent choice.
- CLI: `cerbo agent run --agent codex|antigravity`, man page updated.

## Non-goals

- Sharing the user's own Codex or Antigravity MCP servers or configuration
  with Cerbo sessions; they get only the session's `cerbo` server.
- A sign-in form or OAuth flow inside Cerbo; the person signs in with the
  agent CLI as before.
- Supporting the separate `agy_acp_server` binary (`antigravity-acp` in
  nixpkgs); this uses the installed `agy` CLI's `acp` subcommand, which is
  what `llm-agents.nix` packages as `antigravity-cli`.
- Bumping the wire protocol version beyond adding the new `AgentKind` values.

## Capabilities

### New Capabilities

(none)

### Modified Capabilities

- `agent-sessions`: supported agents, sandbox contents, sign-in detection
  and login hand-off for Codex and Antigravity, private login stores, and
  the CLI agent list.
- `desktop-agent-panel`: the agent picker and missing-agent guidance list
  Codex and Antigravity as well.

## Impact

- `core`: `AgentKind::Codex` and `AgentKind::Antigravity`; `[agent]` fields in
  `core/src/agent.rs`; keyring read helper reuse in `core`; `agent_mcp`
  returns no host servers for the new kinds.
- `cerboid`: registry commands and login files, sandbox homes/env/login
  paths, `antigravity_auth` helper for token hand-off, session hints/titles
  and login preparation, protected host-tool paths.
- `cli`: `--agent codex|antigravity`, man page `cli/man/cerbo.md`.
- Frontend: agent types, labels, commands, login hints, pickers, saved
  selection.
- Tests: unit, daemon session, CLI, frontend; optional ignored real-agent
  checks. No new Cargo or JS dependencies.
