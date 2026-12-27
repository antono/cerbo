# Spec Delta

## ADDED Requirements

### Requirement: OpenCode provider configuration is a login source

OpenCode SHALL count as signed in in `agent_list` when its global
`$XDG_CONFIG_HOME/opencode/opencode.json` (or `~/.config/opencode/opencode.json`)
holds a non-empty `provider` or `providers` object, even when `auth.json` and
`opencode.db` are absent. Session creation SHALL accept that provider
configuration as a login source when no exported database credentials and no
legacy `auth.json` exist.

#### Scenario: Provider config only
- **WHEN** OpenCode has no `auth.json` and no `opencode.db` but `opencode.json` has a `providers` entry
- **THEN** `agent_list` reports OpenCode signed in and a session starts

#### Scenario: No login source at all
- **WHEN** `auth.json` and `opencode.db` are absent and `opencode.json` has no non-empty provider section
- **THEN** OpenCode is reported as not signed in and starting a session fails with the standard hint

### Requirement: OpenCode provider configuration reaches the agent

Before an OpenCode session starts, the daemon SHALL write the host's `provider`
and `providers` sections into the agent home's own
`$XDG_CONFIG_HOME/opencode/opencode.json` with mode 0600, resolving every
`{file:PATH}` reference in those sections to the referenced file's content on
the host. It SHALL NOT copy the rest of the host config (`mcp`, `plugin`,
`command`, `agents`, `skills`) and SHALL remove a stale agent-home config when
the host has no provider sections.

#### Scenario: File-backed provider key in the sandbox
- **WHEN** the host config has `providers.opencode-go.settings.apiKey = "{file:/home/user/.config/opencode/key}"` and the session runs under bubblewrap
- **THEN** the agent home's `opencode.json` contains that key's content under the same provider, is owner-only, and the host home and key path are not bound into the sandbox

#### Scenario: Rest of the host config stays out
- **WHEN** the host `opencode.json` also has `mcp`, `plugin` and `command` sections
- **THEN** the agent home's config has only `provider`/`providers`
- **AND** MCP servers still come only from the existing switched table

#### Scenario: Stale config removed
- **WHEN** an agent home has provider config from an earlier session and the host now has none
- **THEN** the next session start removes the agent home's `opencode.json`

#### Scenario: Stale stored credential for a configured provider
- **WHEN** the host config gives `providers.opencode.settings.apiKey` and the agent home's `opencode.db` still holds an old credential for `opencode`
- **THEN** session start removes that stored credential before launching the agent, so the configured key authenticates the provider
