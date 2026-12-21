# Agilo

← [Concepts](cerbo:///341a2c9f-a428-4546-8abf-5b0788092ba9)

**[Agilo]{schema:SoftwareApplication}** is the [Agent](cerbo:///1ed35740-a914-42a4-86c4-ad3beb1f242b) built into [Cerbo]{schema:SoftwareApplication}. It needs no separate agent program, only a model you can reach.

> **In plain words:** if you don't use [Claude Code]{schema:SoftwareApplication} or [OpenCode]{schema:SoftwareApplication}, Agilo is the assistant that comes with Cerbo. Point it at a model provider, or at a model running on your own computer, and it is ready.

## Key facts

- Works with any OpenAI-compatible Chat Completions API: [OpenAI]{schema:Organization}, [OpenRouter]{schema:Organization}, a company gateway, or a local [Ollama]{schema:SoftwareApplication} or [llama.cpp]{schema:SoftwareApplication} server.
- Its only tools are the [MCP](cerbo:///076f8d88-af45-40d4-b4fe-cb037e862aee) servers of its session, the vault's `cerbo` among them, so every change goes through the permission level.
- Reads the vault's `AGENTS.md` into its instructions, with its `SOUL.md` (its values; a `SOUL.md` in the vault replaces it) and the session's facts: model, context window, tokens spent, date.
- The only agent of the Android app, where it runs inside the app.
- Choose it in the agent picker of the Agent tab, or run it headless with `cerbo agent run --agent agilo`.
- Configure it with `cerbo agent agilo --base-url … --model … --api-key-stdin`. The key is read from stdin, so it doesn't end up in your shell history.

## In the tutorial

- [2. Getting Started](cerbo:///5231411a-0944-43af-ba0b-db0f663ea3ef)
- [3. AI Agents and MCP](cerbo:///1b051d69-606b-42d6-b02b-fc3e117f8156)