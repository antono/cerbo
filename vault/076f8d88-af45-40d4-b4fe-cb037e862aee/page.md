# MCP

← [Concepts](cerbo:///341a2c9f-a428-4546-8abf-5b0788092ba9)

**[MCP]{schema:DefinedTerm}** (Model Context Protocol) is the open standard an [Agent](cerbo:///1ed35740-a914-42a4-86c4-ad3beb1f242b) uses to talk to [Cerbo]{schema:SoftwareApplication}. `cerbo mcp` is the MCP server for one vault.

> **In plain words:** MCP is a universal plug between AI assistants and programs. Cerbo provides the socket; any assistant that speaks MCP can plug in and use your notes.

## Key facts

- One server per vault: `cerbo mcp --vault <name>`. Pages of other vaults are reported as not found.
- Connect [Claude Code]{schema:SoftwareApplication} with `claude mcp add cerbo -- cerbo mcp --vault Notes`. Other clients, such as [OpenCode]{schema:SoftwareApplication}, run the same command as a stdio server.
- Read tools are always offered. Write tools are offered only in `approve` or `auto` mode.
- The server forwards every call to the Cerbo daemon, which checks it against the vault's permission level.
- The `guide` tool teaches the agent how to work with the vault.

## In the tutorial

- [3. AI Agents and MCP](cerbo:///1b051d69-606b-42d6-b02b-fc3e117f8156)
