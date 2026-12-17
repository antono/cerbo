## MODIFIED Requirements

### Requirement: The agent can search the web and run commands

Of its own tools the agent SHALL get only the shell and the web (search and fetching a page); its tools for reading and writing files SHALL stay denied. Each use SHALL be a permission request answered by the vault's agent permission: under `auto` every request SHALL be allowed without asking, whatever the tool (shell commands with or without the sandbox, the web, the user's own MCP servers, tools Cerbo does not recognise); under `read` and `approve` the person SHALL be asked. The answer SHALL allow only this one use.

#### Scenario: Web search under auto
- **WHEN** an agent in an `auto` vault searches the web
- **THEN** the search SHALL run without an approval card

#### Scenario: Command under auto in the sandbox
- **WHEN** an agent in an `auto` vault running under bwrap runs `ls`
- **THEN** the command SHALL run without an approval card and SHALL NOT be able to change the vault folder

#### Scenario: Command under auto without the sandbox
- **WHEN** `agent.sandbox = "none"` and an agent in an `auto` vault runs a command
- **THEN** the command SHALL run without an approval card

#### Scenario: The user's own MCP tool under auto
- **WHEN** an agent in an `auto` vault calls a tool of one of the user's own MCP servers
- **THEN** the call SHALL run without an approval card

#### Scenario: Command under approve
- **WHEN** an agent in an `approve` vault runs `ls`
- **THEN** an approval card with the command SHALL be shown first
