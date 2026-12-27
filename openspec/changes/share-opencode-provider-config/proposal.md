# Proposal: Share OpenCode's provider configuration with the agent

## Why

OpenCode can take a model provider's credential from its global `opencode.json`
(`providers.<id>.settings.apiKey`, commonly a `{file:...}` reference to a
secret file) rather than from `auth.json` or `opencode.db`. On this host both
`providers.opencode` and `providers.opencode-go` point at the OpenCode Go
workspace key file, while the old `opencode` credential in `opencode.db` is an
expired key.

Cerbo's sandbox gave the agent neither the host `opencode.json` nor a readable
copy of the secret it references, so a session with the current OpenCode 2
started without any provider configuration, picked the stale expired database
credential and failed every turn with "Authentication required: provider
authentication required" (OpenCode's log named the expired API key). A host
signed in only through provider configuration was also listed as not signed in.

## What Changes

- Copy only the `provider` and `providers` sections of the host's
  `$XDG_CONFIG_HOME/opencode/opencode.json` into the agent home's own
  `$XDG_CONFIG_HOME/opencode/opencode.json` before the agent starts. Other
  sections (MCP servers, plugins, commands, agents, skills) are not copied.
- Resolve `{file:...}` references in those sections on the host into the
  referenced file's content when writing the agent's copy, so a secret outside
  the sandbox still works while the host home stays hidden. Write the file
  owner-only (0600), and remove a stale copy when the host has no provider
  configuration.
- Count a non-empty `provider` or `providers` section as an OpenCode login in
  `agent_list` and accept it as a login source at session start when neither
  exported database credentials nor a legacy `auth.json` exist.
- When a configured provider has an explicit API key, remove any stale
  credential for that provider from the agent home's own `opencode.db` (for
  example an expired old `opencode` key) so the configured key wins.

## Non-goals

- Do not copy the rest of the host `opencode.json` (MCP servers stay filtered
  by the vault's `mcp.toml` switches; plugins, commands, agents and skills stay
  out).
- Do not bind the host's home or its `opencode.db` into the sandbox.
- Do not change RPC, UI or the existing database credential import/legacy
  `auth.json` paths.

## Capabilities

### New Capabilities

(none)

### Modified Capabilities

- `agent-sessions`: OpenCode provider configuration is a login source and is
  shared into the agent home with its file references resolved.

## Impact

- `cerboid/src/opencode_auth.rs`: read and filter the host provider sections,
  resolve `{file:...}` values, write/remove the agent-home config, and accept
  provider configuration in `prepare_login`.
- `cerboid/src/agents.rs`: `AgentEntry::logged_in` counts OpenCode provider
  configuration; detection records it from `HostEnv`.
- Tests: unit tests in `opencode_auth.rs` and `agents.rs`, daemon session test
  with and without bubblewrap in `cerboid/tests/sessions.rs`, an e2e spec
  `agent-opencode-provider.e2e.ts` with harness setup in `e2e/session.ts`, and
  a real OpenCode ignored smoke test.
- `cli/man/cerbo.md`: document the provider configuration share.
