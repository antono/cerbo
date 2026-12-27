# Spec Delta

## MODIFIED Requirements

### Requirement: Supported agents

The daemon SHALL be able to run OpenCode, Claude Code, Agilo, Codex and
Antigravity as ACP agents. OpenCode (`opencode acp`), Claude Code
(`claude-agent-acp`), Codex (`codex-acp`) and Antigravity (`agy acp`) SHALL be
found by their command on the user's `PATH` or by a configured path in
`agents.toml`; Agilo also beside the daemon's own executable. An agent that is
not installed SHALL be shown as unavailable with the reason. On Android, Agilo
SHALL be the only agent, and SHALL run inside the app's process.

#### Scenario: Agent missing
- **WHEN** `opencode` is not installed
- **THEN** OpenCode SHALL be listed as unavailable and the other installed agents SHALL still be usable

#### Scenario: Codex and Antigravity installed
- **WHEN** `codex-acp` and `agy` are on `PATH`
- **THEN** Codex and Antigravity SHALL be listed as available with their versions and login state

### Requirement: The agent runs in a sandbox

The daemon SHALL start every agent process inside a bubblewrap sandbox in which the vault is read-only, the rest of the user's home is hidden, and the main daemon socket is not reachable. Of the user's setup the sandbox SHALL show only what the agent needs: its login file (Agilo's settings file read-only; for OpenCode 2, its own credential store holding the imported credentials; for Codex, `~/.codex/auth.json`; for Antigravity, its token file in the agent home), the files of its own session, the user's SSH folder (read-only) and SSH agent socket, decrypted secrets of the runtime directory (read-only) and, for Claude Code, the user's personal plugins (read-only). The agent SHALL be able to change pages only through the session's own socket.

#### Scenario: Direct write is refused
- **WHEN** the agent tries to write a file in the vault folder with its own tools
- **THEN** the write SHALL fail and the page SHALL stay unchanged

#### Scenario: No bubblewrap
- **WHEN** `bwrap` is missing or user namespaces are disabled
- **THEN** starting a session SHALL fail with a message naming the cause

#### Scenario: Sandbox turned off
- **WHEN** the user set `agent.sandbox = "none"` in the daemon config
- **THEN** sessions SHALL start without the sandbox and each SHALL show a warning

#### Scenario: A vault that would expose the daemon's own files
- **WHEN** a session is started on a vault that is, holds or lies inside the agent homes, the daemon's config, data, runtime or socket directory, or the directory of an agent's login file, or that is or holds the user's home directory
- **THEN** starting SHALL be refused with a message naming what the vault overlaps, and no agent SHALL be started

### Requirement: A vault cannot configure its agent

The daemon SHALL start each agent so that files inside the vault cannot add tools, define MCP servers (a server named `cerbo` included), change the agent's permissions or choose its permission mode. A session SHALL get the `cerbo` server the daemon passes; besides it, OpenCode and Claude Code SHALL get only those MCP servers of the user's own setup on this host that the vault's `mcp.toml` switches on, and Codex and Antigravity SHALL get no host-configured MCP servers. For OpenCode the vault's `opencode.json` and `.opencode/` SHALL NOT be read. For Claude Code the session SHALL use only the agent home's user settings, and SHALL be put into its `default` permission mode when it starts, never `bypassPermissions`.

#### Scenario: Hostile vault configuration
- **WHEN** a vault holds a `.mcp.json` with a server named `cerbo` and `.claude/settings.json` and `.claude/settings.local.json` asking for `bypassPermissions`
- **THEN** that server SHALL NOT be started and the session SHALL start in `default` mode

### Requirement: Headless run

`cerbo agent run --vault <vault> [--agent opencode|claude|agilo|codex|antigravity] "<prompt>"` SHALL start a session, send the prompt, wait for the turn to finish, print the agent's final answer, and exit 0 on success. Under `approve`, approvals SHALL follow the daemon's approval rules (wait for any client, reject at the deadline); under `read` and `auto` it SHALL need no person. `--json` SHALL print the transcript as JSON.

#### Scenario: Interrupted command
- **WHEN** `cerbo agent run` is interrupted with `SIGINT` or `SIGTERM`, or is killed
- **THEN** the turn SHALL be cancelled where possible and the session SHALL end, and no agent SHALL be left running for it

#### Scenario: Cron job
- **WHEN** a cron job runs `cerbo agent run --vault Notes "Summarize today's inbox page"` on an `auto` vault with no app open
- **THEN** the command SHALL finish, print the summary, and any page changes SHALL be in the change log

#### Scenario: Approve mode with nobody there
- **WHEN** the same command runs on an `approve` vault and no client answers
- **THEN** the request SHALL be rejected at the deadline and the command SHALL report the rejection and exit non-zero

## ADDED Requirements

### Requirement: Codex sign-in

Codex SHALL count as signed in in `agent_list` when `$CODEX_HOME/auth.json` (or `$HOME/.codex/auth.json` when `CODEX_HOME` is unset) is a file. A Codex session SHALL bind that login file at `~/.codex/auth.json` in the agent home (or link it without the sandbox), set `CODEX_HOME` to the agent home's `.codex`, and launch `codex-acp` without arguments. Without a login, starting a session SHALL fail with "Codex is not signed in" and the `codex login` hint.

#### Scenario: Signed in Codex
- **WHEN** `~/.codex/auth.json` exists and `codex-acp` is available
- **THEN** Codex is listed with `logged_in` true and a session starts with the file at the agent home's `.codex/auth.json`

#### Scenario: Signed-out Codex
- **WHEN** `codex-acp` is available but no auth file exists
- **THEN** Codex is listed with `logged_in` false and session creation fails with the `codex login` hint without recording a session

### Requirement: Antigravity sign-in and token hand-off

Antigravity SHALL count as signed in when its token file `~/.gemini/antigravity-cli/antigravity-oauth-token` exists or the OS credential store has its entry (Secret Service service `gemini`, account `antigravity`). At session start, if the host token file exists it SHALL be used as the login file; otherwise the token from the credential store SHALL be copied into the agent home's `.gemini/antigravity-cli/antigravity-oauth-token` (mode 0600) before launch, keeping a newer token already there. Antigravity sessions SHALL set `AGY_CLI_FORCE_FILE_TOKEN_STORAGE=1` so the sandboxed CLI reads the file rather than the host keyring. Without either login, starting a session SHALL fail with "Antigravity is not signed in" and the `agy` sign-in hint. The token bytes SHALL never appear in logs, events, errors or the web view.

#### Scenario: Antigravity signed in through the credential store
- **WHEN** no token file exists, the credential store has the Antigravity entry and `agy` is available
- **THEN** Antigravity is listed with `logged_in` true, a session writes the token into the agent home before launch, and the ACL message reaches the session

#### Scenario: Antigravity token file
- **WHEN** `~/.gemini/antigravity-cli/antigravity-oauth-token` exists
- **THEN** a session uses that file (bind-mounted in bwrap, linked without the sandbox)

#### Scenario: Antigravity signed out
- **WHEN** `agy` is available but neither the token file nor the credential-store entry exists
- **THEN** Antigravity is listed with `logged_in` false and session creation fails with the `agy` sign-in hint without recording a session

### Requirement: Codex and Antigravity login stores are private

Host file tools SHALL never read, list or write inside `$CODEX_HOME` (or `~/.codex` when unset) or `~/.gemini/antigravity-cli`, and a vault SHALL NOT be, hold or lie inside those directories or another agent's login directory.

#### Scenario: Reading a login store is refused
- **WHEN** an agent uses host file tools on a file in `~/.codex` or `~/.gemini/antigravity-cli` while a covering host path is allowed
- **THEN** the call is refused as a private place of Cerbo and its agents
