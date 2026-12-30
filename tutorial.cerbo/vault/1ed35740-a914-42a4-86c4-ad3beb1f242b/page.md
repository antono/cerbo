# Agent

← [Concepts](cerbo:///341a2c9f-a428-4546-8abf-5b0788092ba9)

An **[agent]{schema:DefinedTerm}** is an AI assistant that can use tools. In [Cerbo]{schema:SoftwareApplication} its tools are your [Vault](cerbo:///0eee6ec5-6f8b-4075-a07a-2a2562e26d42): it searches, reads, writes, links and remembers.

> **In plain words:** a chatbot only talks. An agent can also *do* things, like opening your notes, finding the right ones and creating new pages, within the limits you set.

## Key facts

- Cerbo is **AI-native**: agents are first-class users of the vault, and the vault is their long-term memory.
- Supported out of the box: **[OpenCode]{schema:SoftwareApplication}**, **[Claude Agent]{schema:SoftwareApplication}** ([Claude Code]{schema:SoftwareApplication}), **[Codex]{schema:SoftwareApplication}**, **[Antigravity]{schema:SoftwareApplication}** and **[Agilo]{schema:SoftwareApplication}**, the agent built into Cerbo. Any other MCP client can connect too.
- In the desktop app, agents live in the **Agent** tab of the right sidebar.
- Every agent reaches the vault only through MCP, and what it may change is set by the vault's permission level.
- For a long answer, such as a report or a table, an agent can open a **[temporary object]{schema:DefinedTerm}**: it is not in the vault until you press **Save to Vault**, and it is gone when Cerbo closes.
- Agent sessions run in a sandbox and are kept by the Cerbo daemon, so they continue when the window is closed.

## In the tutorial

- [2. Getting Started](cerbo:///5231411a-0944-43af-ba0b-db0f663ea3ef)
- [3. AI Agents and MCP](cerbo:///1b051d69-606b-42d6-b02b-fc3e117f8156)
