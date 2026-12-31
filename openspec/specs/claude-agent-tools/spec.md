# claude-agent-tools Specification

## Purpose

Which tools the Claude agent started by the daemon gets, so its prompt stays small: tool search on, no claude.ai connectors.

## Requirements

### Requirement: Tool search for the Claude agent

The daemon SHALL start the Claude agent with `ToolSearch` among its built-in
tools, so Claude Code defers large tool sets instead of sending every
definition with each request.

#### Scenario: Session options

- **WHEN** the daemon starts a Claude session
- **THEN** the session's `tools` hold `Bash`, `WebFetch`, `WebSearch` and `ToolSearch`, and no tool that edits files or starts agents

### Requirement: No claude.ai connectors in the Claude agent

The Claude agent SHALL NOT load the person's claude.ai connectors: its home
settings SHALL hold `disableClaudeAiConnectors: true` and its environment
`ENABLE_CLAUDEAI_MCP_SERVERS=false`.

#### Scenario: Agent start

- **WHEN** the daemon starts the Claude agent
- **THEN** its settings and environment turn claude.ai connectors off, and the agent keeps the `cerbo` server and the person's own MCP servers
