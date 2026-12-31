# agilo-android Specification

## Purpose

Agilo as the only agent of the Android app, running inside the app process instead of through a separate daemon and agent program.

## Requirements

### Requirement: Agilo is the only agent on Android

On Android the agent registry SHALL list only Agilo. Agilo SHALL be available
without any binary, and signed in when `agilo.toml` exists in the app's config
directory.

#### Scenario: A fresh install

- **WHEN** the agent panel opens on a phone that has never set Agilo up
- **THEN** the panel shows Agilo's set-up form, and no other agent is offered

#### Scenario: The Agent tab on a phone

- **WHEN** the right panel opens on a phone
- **THEN** its tab strip has the Agent tab, as on the desktop, and the agent picker and the empty states name only Agilo

### Requirement: Agilo runs inside the app on Android

On Android the daemon SHALL run each Agilo session in the app's own process:
ACP over in-memory pipes, the agent loop on its own thread, and the vault's
tools served in-process, connected to the session's socket. Ending the
session or stopping the daemon SHALL stop the agent thread's work without
ending the app.

#### Scenario: A chat on the phone

- **WHEN** Agilo is set up and the person sends a message on a phone
- **THEN** Agilo answers through the API and can call the vault's tools, held to the vault's agent level

#### Scenario: Ending a session

- **WHEN** the person ends an Agilo session on a phone
- **THEN** the session ends and the app keeps running

### Requirement: One MCP server for the CLI and in-process

The vault's MCP server SHALL be one implementation, served over stdio by
`cerbo mcp` and over an in-memory pipe in-process, with the same tools,
guides and permission filtering.

#### Scenario: `cerbo mcp` unchanged

- **WHEN** an agent CLI runs `cerbo mcp --vault Notes`
- **THEN** it gets the same tools and guides as before the move
