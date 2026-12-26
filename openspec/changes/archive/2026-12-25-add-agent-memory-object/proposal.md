# Proposal

## Why

An agent that works in a vault through cerboid keeps what it learns about that
vault outside the vault: Claude Code writes its auto memory to
`~/.local/share/cerbo/agents/claude/home/.claude/projects/<escaped vault path>/memory/`.
That directory is on one machine only and keyed by the vault's absolute path,
so a fresh `git clone` on another device, or a moved vault, starts with an
agent that has forgotten everything. A vault is one git repository; what the
agent knows about it belongs there too, so a checkout plus an agent gives the
same result everywhere.

## What Changes

- A new object type, **Memory**: one object per remembered fact, stored like
  every object under `vault/<uuid>/`, with a title, a one-line description, a
  kind (`user`, `feedback`, `project`, `reference`) and a Markdown body that
  may link to pages and other memories with `cerbo:///<uuid>`.
- New `cerbo` MCP tools to list, read, write and delete memories. Writing or
  deleting a memory is always an explicit tool call and never waits for a
  person under the `approve` and `auto` permissions (under `read` it is
  refused, as every change is); when the vault has git, each
  such call is committed at once, on its own, so every memory change can be
  seen and reverted in the history.
- At the start of every agent session the vault's memory index (title and
  description of each memory) is given to the agent with the `cerbo` MCP
  server's instructions, for every agent kind.
- Claude Code's own auto memory is switched off in cerboid's agent sessions,
  so there is one memory and it is the vault's.
- The sidebar tree's type filter hides memories by default, as it hides
  attachments.
- The memories already written by Claude in the agent home are moved into
  their vaults once, by hand, with the new tools; no migration code ships.

## Capabilities

### New Capabilities

- `agent-memory`: the Memory object, the MCP tools that read and change
  memories, how memory changes are permitted and committed, and how the index
  reaches the agent at session start.

### Modified Capabilities

- `object-tree`: the type filter hides memories by default, besides
  attachments.

## Non-goals

- Keeping agent session transcripts in the vault: they are large and private
  and stay in the agent home.
- Memory commands in the `cerbo` command line tool.
- A dedicated memory viewer: a memory opens in the page editor.
- Semantic search over memories, or memories appearing in `list_pages`,
  `search_text` and other page tools.
- Reading a vault's own `CLAUDE.md` or `.claude/` settings: the session keeps
  `settingSources: ["user"]`.
- Automatic import of Claude's existing auto memory.

## Impact

- `core`: `ObjectType::Memory`, its class `cerbo:AgentMemory` in `meta.ttl`,
  memory read/write/list, a commit limited to one memory object.
- `cli` (`cerbo mcp`): memory tools, memory index in the server instructions,
  a `memory` guide topic.
- `cerboid`: the write gate lets memory calls through without approval;
  `CLAUDE_CODE_DISABLE_AUTO_MEMORY=1` in the Claude agent's environment.
- Desktop UI: tree filter default, Memory icon and label; e2e on desktop and
  phone sizes.
