# agent-mcp-switches Specification

## Purpose

TBD - created by archiving change agent-mcp-switches. Update Purpose after archive.

## Requirements

### Requirement: Switches in the vault

A vault SHALL keep the agent's MCP switches in `mcp.toml` at its root, one
table per server name with `enabled = true|false`. A server the file does not
name SHALL be off. A name in the file that this host does not have SHALL be
kept and ignored.

#### Scenario: A new server on the host

- **WHEN** the person's setup gains an MCP server that `mcp.toml` does not name
- **THEN** sessions start without it, and the settings list it switched off

#### Scenario: Another host

- **WHEN** the vault is opened on a host without the server `blender`, and `mcp.toml` switches it on
- **THEN** sessions start without it, and the file still has its switch

### Requirement: Sessions get only switched-on servers

An agent session SHALL get the `cerbo` server and the switched-on servers
found on this host, and no other MCP server of the person's setup or the
vault. A server that looks like `cerbo` SHALL never be listed.

#### Scenario: Claude with one server on

- **WHEN** `mcphub` (HTTP) is on and a user-scope server `notes` is off
- **THEN** the Claude session has `cerbo` and `mcphub`, and the agent's settings deny `notes`, which does not start

#### Scenario: OpenCode

- **WHEN** an OpenCode session starts
- **THEN** its config's `mcp` table holds only the switched-on servers of OpenCode's setup

### Requirement: Switching in the agent settings

The agent settings SHALL list the MCP servers found on this host for the
chosen agent, each with its source and a switch. A switch SHALL be written to
`mcp.toml` at once and SHALL apply to sessions started after it.

#### Scenario: Turning a server on

- **WHEN** the person turns `mcphub` on
- **THEN** `mcp.toml` holds `[servers.mcphub] enabled = true`, and the next new session has its tools

#### Scenario: On a phone

- **WHEN** the list is shown on a phone-sized window
- **THEN** every server's switch is on screen
