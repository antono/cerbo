# Design: Call the Claude agent "Claude Agent"

## Decisions

- **D1 Only the display name changes.** It lives in two places: `AGENT_LABELS`
  (frontend) and `agent_title` (daemon). The id `claude` is stored in sessions
  and settings, so changing it would need a migration for no gain.
- **D2 The program keeps its name.** Where Cerbo speaks of the installed
  program (for example "This computer's Claude Code setup has no MCP
  servers"), "Claude Code" is a plain, correct reference.
