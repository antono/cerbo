# agent-session-history Specification

## Purpose

TBD - created by archiving change agent-session-history-tools. Update Purpose after archive.

## Requirements

### Requirement: Agent session history tools

The MCP server SHALL offer two read-only tools at every vault permission level:
`session_list`, which lists the stored sessions of the current vault newest
first with their id, agent, title, state and times, and `session_read`, which
returns the stored feed events of one session of the current vault (messages,
tool calls, page changes, approvals and outcomes), paging with `after_seq` and
`limit`. The tools SHALL NOT create, send to, end, resume or delete sessions.

#### Scenario: List the vault's sessions

- **WHEN** a vault has sessions with OpenCode, Claude and Agilo and an agent lists sessions
- **THEN** all of them SHALL be listed newest first with their agent and title

#### Scenario: Read another agent's history

- **WHEN** an agent reads a Claude session of the same vault from its OpenCode session
- **THEN** it SHALL receive that session's stored events, including the user's messages, the agent's answers and tool calls

#### Scenario: Page a long history

- **WHEN** an agent reads with a `limit` and then passes the last `seq` as `after_seq`
- **THEN** the next call SHALL return only the following events

#### Scenario: Read-only vault

- **WHEN** the vault permission is `read`
- **THEN** both tools SHALL be listed and no session-changing tool SHALL be offered

### Requirement: Session history stays within the bound vault

An agent connection SHALL be allowed to list the sessions of its bound vault
and read the events of sessions of that vault only. Listing all vaults,
reading an unknown session or a session of another vault, and every other
session operation (create, send, cancel, end, delete, option change) SHALL be
refused.

#### Scenario: Another vault's session

- **WHEN** an agent bound to vault A asks for the events of a session of vault B
- **THEN** the daemon SHALL refuse it and return no events

#### Scenario: Listing every vault

- **WHEN** an agent asks for the session list without naming its vault
- **THEN** the daemon SHALL refuse it

#### Scenario: Other session operations

- **WHEN** an agent tries to send to or delete a session of its own vault through the daemon session API
- **THEN** the daemon SHALL refuse it as it does today
