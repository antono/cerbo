## ADDED Requirements

### Requirement: Volo is the only agent on Android

On Android the agent registry SHALL list only Volo. Volo SHALL be available
without any binary, and signed in when `volo.toml` exists in the app's config
directory.

#### Scenario: A fresh install

- **WHEN** the agent panel opens on a phone that has never set Volo up
- **THEN** the panel shows Volo's set-up form, and no other agent is offered

### Requirement: Volo runs inside the app on Android

On Android the daemon SHALL run each Volo session in the app's own process:
ACP over in-memory pipes, the agent loop on its own thread, and the vault's
tools served in-process, connected to the session's socket. Ending the
session or stopping the daemon SHALL stop the agent thread's work without
ending the app.

#### Scenario: A chat on the phone

- **WHEN** Volo is set up and the person sends a message on a phone
- **THEN** Volo answers through the API and can call the vault's tools, held to the vault's agent level

#### Scenario: Ending a session

- **WHEN** the person ends a Volo session on a phone
- **THEN** the session ends and the app keeps running

### Requirement: One MCP server for the CLI and in-process

The vault's MCP server SHALL be one implementation, served over stdio by
`cerbo mcp` and over an in-memory pipe in-process, with the same tools,
guides and permission filtering.

#### Scenario: `cerbo mcp` unchanged

- **WHEN** an agent CLI runs `cerbo mcp --vault Notes`
- **THEN** it gets the same tools and guides as before the move
