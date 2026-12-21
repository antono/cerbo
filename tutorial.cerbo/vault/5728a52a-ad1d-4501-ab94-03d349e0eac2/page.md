# Host Access

← [Concepts](cerbo:///341a2c9f-a428-4546-8abf-5b0788092ba9)

**[Host access]{schema:DefinedTerm}** lets an [Agent](cerbo:///1ed35740-a914-42a4-86c4-ad3beb1f242b) read or write files **outside** the vault, in folders you allow. It is off by default. 🔴 *Advanced.*

> **In plain words:** normally the agent only sees your notes. Host access opens a door to chosen folders on your computer, for example an inbox of documents to import.

## Key facts

- It is a separate switch, independent of the [Permission Level](cerbo:///8f55780c-4c6b-4f15-bb2c-bf147e2ffb3f): `cerbo vault agent <vault> host on|off`.
- Allowed paths: `cerbo vault agent <vault> host-path add <path> [--write]`, or the list in the Agent tab, one row per path with a **Write** switch. Paths on the list are open without asking.
- Any other path asks for approval **every time**, even in Auto.
- Never reachable: `~/.ssh`, `~/.gnupg`, `~/.aws`, [Cerbo]{schema:SoftwareApplication}'s own files and other vaults.
- There is no tool to delete, move or run anything outside the vault, and every host action is logged.
- The [Sandbox](cerbo:///50cc0e34-e932-4b2f-bdd0-a7129fb8fbac) is unchanged: Cerbo performs the file operation on the agent's behalf.
- ⚠️ Keep the list narrow, and never add your whole home folder.

## In the tutorial

- [3. AI Agents and MCP](cerbo:///1b051d69-606b-42d6-b02b-fc3e117f8156)