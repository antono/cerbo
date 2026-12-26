# Sandbox

← [Concepts](cerbo:///341a2c9f-a428-4546-8abf-5b0788092ba9)

The **[sandbox]{schema:DefinedTerm}** is the isolated environment in which [Cerbo]{schema:SoftwareApplication} runs an [Agent](cerbo:///1ed35740-a914-42a4-86c4-ad3beb1f242b) session, built with [bubblewrap]{schema:SoftwareApplication}.

> **In plain words:** the agent works in a closed room. It sees the vault through a window but can only change it by asking Cerbo, and most of your computer isn't in the room at all.

## Key facts

- Inside the sandbox the vault is **read-only**. The agent can change it only through [MCP](cerbo:///076f8d88-af45-40d4-b4fe-cb037e862aee) and the permission level.
- The agent gets a private home folder with only its login file and the MCP servers of your own configuration.
- The agent's built-in tools for reading and writing files are switched off; it keeps the shell and the web.
- Configuration found inside the vault (`.mcp.json`, `opencode.json` and so on) can't add tools or loosen the rules.
- ⚠️ The network is **not** limited, because the agent needs to reach its model API.
- Without `bubblewrap`, sessions are refused, unless you explicitly set `sandbox = "none"`.

## In the tutorial

- [3. AI Agents and MCP](cerbo:///1b051d69-606b-42d6-b02b-fc3e117f8156)
