# Spec Delta

## MODIFIED Requirements

### Requirement: The agent runs in a sandbox

The daemon SHALL start every agent process inside a bubblewrap sandbox in which the vault is read-only, the rest of the user's home is hidden, and the main daemon socket is not reachable. Of the user's setup the sandbox SHALL show only what the agent needs: its login file (Agilo's settings file read-only; for OpenCode 2, its own credential store holding the imported credentials), the files of its own session, the user's SSH folder (read-only) and SSH agent socket, decrypted secrets of the runtime directory (read-only) and, for Claude Code, the user's personal plugins (read-only). The agent SHALL be able to change pages only through the session's own socket.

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

## ADDED Requirements

### Requirement: OpenCode sign-in detection

OpenCode SHALL count as signed in in `agent_list` when `$XDG_DATA_HOME/opencode/auth.json` (or `$HOME/.local/share/opencode/auth.json` without `XDG_DATA_HOME`) is a file, or when `opencode.db` in the same directory exists and is non-empty.

#### Scenario: Legacy login file
- **WHEN** `auth.json` exists and `opencode.db` does not
- **THEN** OpenCode is listed with `logged_in` true

#### Scenario: OpenCode 2 database login
- **WHEN** `auth.json` does not exist and `opencode.db` exists with non-zero size
- **THEN** OpenCode is listed with `logged_in` true

#### Scenario: Neither login store
- **WHEN** neither `auth.json` nor a non-empty `opencode.db` exists
- **THEN** OpenCode is listed with `logged_in` false, and starting a session fails with "OpenCode is not signed in" and the `opencode auth login` hint

### Requirement: OpenCode model credentials reach the agent

At OpenCode session start, the daemon SHALL copy OpenCode's stored model credentials from the host into the agent's own home using OpenCode's credential export and import commands when available, without starting or calling the user's background service, without loading project configuration or the user's global OpenCode config and MCP servers, and without mounting or copying the user's `opencode.db`.

#### Scenario: Signed in only through OpenCode 2 database
- **WHEN** `auth.json` is absent, the host's OpenCode credential database holds model credentials and OpenCode supports `auth export`/`auth import`
- **THEN** those model credentials are imported into the agent home's own OpenCode store before the agent starts, session creation succeeds, and no `auth.json` from the host is bound or linked into the agent home

#### Scenario: Only MCP credentials stored
- **WHEN** credential export succeeds but every exported credential belongs to an MCP server (`integrationID` starting with `mcp_`) and there is no legacy `auth.json` fallback
- **THEN** session creation fails with "OpenCode is not signed in" and the `opencode auth login` hint, and no session is recorded

#### Scenario: Import into the agent home fails
- **WHEN** model credentials are exported but OpenCode's credential import into the agent home fails or times out
- **THEN** session creation fails with an error naming the import failure, and no session is recorded

#### Scenario: Export unsupported falls back to auth.json
- **WHEN** `opencode auth export` is unsupported or fails and `$XDG_DATA_HOME/opencode/auth.json` is a file
- **THEN** the session starts with the legacy login file (bind-mounted in the sandbox, symlinked into the agent home without the sandbox)

#### Scenario: Host OpenCode database stays outside the sandbox
- **WHEN** an OpenCode 2 session runs in the bubblewrap sandbox after credentials were imported
- **THEN** the agent's OpenCode data directory is its own agent home and the host's real `opencode.db` is not bound into the sandbox

### Requirement: OpenCode credential files are private

Host file tools SHALL never read, list or write inside `$XDG_DATA_HOME/opencode/` (or `$HOME/.local/share/opencode/`), including `opencode.db`, its WAL and SHM files and `auth.json`, even when a broader host path is allowed.

#### Scenario: Reading the OpenCode database is refused
- **WHEN** an agent uses host file tools on `opencode.db` or `auth.json` inside the OpenCode data directory while a covering host path is allowed
- **THEN** the call is refused as a private place of Cerbo and its agents
