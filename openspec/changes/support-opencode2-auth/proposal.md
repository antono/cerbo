# Proposal

## Why

OpenCode 2 stores logins in SQLite at `$XDG_DATA_HOME/opencode/opencode.db` (table `credential`) instead of `auth.json`. Cerbo checks only `auth.json` to decide whether OpenCode is signed in and bind-mounts only `auth.json` into the sandbox, so a signed-in OpenCode 2 install shows "OpenCode is not signed in: run `opencode auth login` in a terminal" in the desktop panel — and following that hint never creates `auth.json`.

## What Changes

- Count OpenCode as signed in when either `$XDG_DATA_HOME/opencode/auth.json` is a file or `$XDG_DATA_HOME/opencode/opencode.db` exists and is non-empty.
- At OpenCode session start, try the OpenCode 2 CLI interface (`opencode auth export --standalone`) with an isolated configuration, state and cache directory and without project configuration. Filter out MCP-server OAuth credentials (`integrationID` starting with `mcp_`). When model credentials are found, import them into the agent's own home (`$XDG_DATA_HOME/cerbo/agents/opencode/home`) with `opencode auth import --standalone` before starting `opencode acp`, and do not bind the host's `auth.json` over it.
- When `opencode auth export` succeeds but leaves no model credentials, fail session creation with the standard "OpenCode is not signed in" message and leave no session behind.
- When `opencode auth export` is unsupported (OpenCode 1, or a test's scripted agent) or fails to return credentials JSON, fall back to the existing `auth.json` login file (bind-mounted in the sandbox or symlinked without the sandbox). When neither login source works, fail with the "not signed in" message.
- Guard all of `$XDG_DATA_HOME/opencode/` (including `opencode.db`, its WAL/SHM files and `auth.json`) from host file tools, as it already is from vault placement.

## Non-goals

- Mounting or copying the host's whole `opencode.db` into the agent home: it holds the person's own sessions, messages and projects, and would be overwritten on re-copy or leak history.
- Passing the person's `provider`/`providers` configuration blocks or environment-only API keys to the agent; OpenCode's stored credentials are the login source.
- Changing the RPC protocol or desktop UI components: the existing `AgentInfo.logged_in` flag and "not signed in" states are enough.

## Capabilities

### New Capabilities

(none)

### Modified Capabilities

- `agent-sessions`: how OpenCode is judged signed in and how its model login reaches the agent in and out of the sandbox, and which OpenCode files are private from host file tools and vault placement.

## Impact

- `cerboid/src/agents.rs`: `logged_in` for OpenCode also checks a non-empty `opencode.db`; a shared bounded subprocess runner for short OpenCode CLI calls.
- New `cerboid/src/opencode_auth.rs` (registered in `cerboid/src/lib.rs`): isolated `auth export` / `auth import` helpers and filtering of MCP credentials, with timeouts and captured stderr.
- `cerboid/src/sessions/mod.rs`: before `sandbox::plan`, prepare OpenCode credentials in `agent_home` (via `spawn_blocking`) and choose `SessionSpec::login_file` accordingly.
- `cerboid/src/server.rs`: `host_guard` protects `$XDG_DATA_HOME/opencode/` instead of only `auth.json`.
- `cli/man/cerbo.md`: update the agent login / sandbox description to mention OpenCode 2's `opencode.db` and imported credentials.
- Tests: unit tests in `agents.rs` and `opencode_auth.rs`; integration tests in `cerboid/tests/sessions.rs` and `cerboid/tests/host_access.rs` using a scripted stand-in for `opencode auth export`/`import`; an ignored real-binary test in `cerboid/tests/real_agents.rs`. No new Cargo dependencies and no RPC changes.
