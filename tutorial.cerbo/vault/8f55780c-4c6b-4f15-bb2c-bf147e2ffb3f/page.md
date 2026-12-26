# Permission Level

← [Concepts](cerbo:///341a2c9f-a428-4546-8abf-5b0788092ba9)

The **[permission level]{schema:DefinedTerm}** decides what an [Agent](cerbo:///1ed35740-a914-42a4-86c4-ad3beb1f242b) may change in a vault. It is set per vault, and only by you.

> **In plain words:** like the rights you give a guest. They can look around, suggest changes and wait for your OK, or change things themselves.

## The three levels

| Level | Write tools? | A change… |
|-------|--------------|-----------|
| **[Read-only]{schema:DefinedTerm}** (`read`, default) | no | is refused |
| **[Approve]{schema:DefinedTerm}** (`approve`) | yes | waits for your approval |
| **[Auto]{schema:DefinedTerm}** (`auto`) | yes | applies at once and is logged |

## Key facts

- Set it in the Agent tab's settings (widening asks you to confirm) or with `cerbo vault agent <vault> <level>`.
- No [MCP](cerbo:///076f8d88-af45-40d4-b4fe-cb037e862aee) tool reads or changes the level, so an agent can't raise its own access.
- At every level, deleting moves a page to the [Trash](cerbo:///ccf5b563-0b29-4989-8822-a20d87165457).
- Changes you make yourself are never limited by the level.

## In the tutorial

- [2. Getting Started](cerbo:///5231411a-0944-43af-ba0b-db0f663ea3ef)
- [3. AI Agents and MCP](cerbo:///1b051d69-606b-42d6-b02b-fc3e117f8156)
