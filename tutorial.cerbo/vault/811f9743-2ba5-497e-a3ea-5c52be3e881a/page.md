# Memory

← [Concepts](cerbo:///341a2c9f-a428-4546-8abf-5b0788092ba9)

A **[memory]{schema:DefinedTerm}** is something an [Agent](cerbo:///1ed35740-a914-42a4-86c4-ad3beb1f242b) chose to remember about the [Vault](cerbo:///0eee6ec5-6f8b-4075-a07a-2a2562e26d42) or about you, stored in the vault so that every later session starts with it.

> **In plain words:** an AI assistant normally forgets everything when the chat ends. Memories are its notebook: "this person prefers short pages", "the project uses schema.org types". It reads them at the start of each new conversation.

## Key facts

- This is what makes [Cerbo]{schema:SoftwareApplication} a **[memory layer for agents]{schema:DefinedTerm}**.
- Four kinds: `user` (about you), `feedback` (how you like things done), `project` and `reference`.
- Stored in the vault as Memory objects, new ones in the folder `Agent memory`. You can read, edit or delete them like any page.
- Agents use `memory_list`, `memory_read`, `memory_create`, `memory_update` and `memory_delete`. Saving a memory never waits for approval, and `memory_update` refuses to overwrite a newer version.
- Ask for one directly: "Remember that …".

## In the tutorial

- [1. Core Concepts](cerbo:///ef0baea4-b6b8-4511-bd35-d4d06666c2d2)
- [3. AI Agents and MCP](cerbo:///1b051d69-606b-42d6-b02b-fc3e117f8156)
- [5. Tips and Cheat Sheet](cerbo:///14b834c3-edc6-43b0-b9c5-7870820d4167)