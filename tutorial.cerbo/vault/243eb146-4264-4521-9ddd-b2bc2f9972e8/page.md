# Approval

← [Concepts](cerbo:///341a2c9f-a428-4546-8abf-5b0788092ba9)

An **[approval]{schema:DefinedTerm}** is your yes or no to a change an [Agent](cerbo:///1ed35740-a914-42a4-86c4-ad3beb1f242b) wants to make, when the vault's [Permission Level](cerbo:///8f55780c-4c6b-4f15-bb2c-bf147e2ffb3f) is **Approve**.

> **In plain words:** the agent proposes, you decide. You see exactly what would change before it happens.

## Key facts

- In the Agent tab, each request is an **[approval card]{schema:DefinedTerm}** with the page and the diff, and **Approve** and **Reject** buttons. When the tab is closed, its icon shows a waiting mark.
- The same queue is available from the CLI: `cerbo approvals list`, `cerbo approvals approve <ID>` and `cerbo approvals reject <ID>`.
- A request nobody answers within **10 minutes** counts as rejected (`approval_timeout_secs` in `agents.toml`).
- An approved edit applies only if the page hasn't changed since the agent read it. Otherwise it is refused, and nothing is overwritten.
- Some actions always ask, even in Auto: importing an ontology from the web, and reaching files outside the vault that aren't on the allowed list.
- What agents changed is listed by `cerbo approvals log <vault>`.

## In the tutorial

- [2. Getting Started](cerbo:///5231411a-0944-43af-ba0b-db0f663ea3ef)
- [3. AI Agents and MCP](cerbo:///1b051d69-606b-42d6-b02b-fc3e117f8156)
