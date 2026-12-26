# Design

## Context

See proposal.md for why. Today:

- cerboid runs each agent in bubblewrap with one home per agent kind,
  `~/.local/share/cerbo/agents/<kind>/home`, shared by every vault
  (`sandbox::prepare_home`). The vault is bound read-only; the agent changes
  it only through the `cerbo` MCP tools over the session socket.
- Claude runs with `settingSources: ["user"]` (`sandbox::claude_session_meta`),
  so a vault's `CLAUDE.md` and `.claude/` are not read. Auto memory is not
  governed by `settingSources`: it lives at
  `$CLAUDE_CONFIG_DIR/projects/<project>/memory/` and is switched off with
  `CLAUDE_CODE_DISABLE_AUTO_MEMORY=1` or `autoMemoryEnabled: false`
  ([memory docs](https://code.claude.com/docs/en/memory.md#auto-memory),
  [Agent SDK features](https://code.claude.com/docs/en/agent-sdk/claude-code-features.md)).
- Every agent write goes through the daemon's gate (`server.rs`, by the
  vault's `AgentPermission`: `read` refuses, `approve` queues an approval card,
  `auto` applies). Commits are made by the Commit button, the agent's
  `git_commit` tool or at exit; there is no commit per write.
- Object types are `ObjectType` in `core/src/object.rs`; each maps to an
  `rdf:type` class in `meta.ttl` (schema.org so far).

## Goals / Non-Goals

**Goals:**

- Memory is vault data, versioned with the vault, the same for every agent kind.
- Remembering costs the person nothing (no card), yet every memory change is
  an explicit, named tool call and a commit of its own.

**Non-Goals:**

- See proposal.md, Non-goals. In addition: no per-agent or per-device memory
  scopes; no expiry or size quota beyond the index cut-off; no change to where
  session transcripts are kept (`CLAUDE_CODE_PROJECT_DIR_NAME` would orphan
  existing sessions that cerboid resumes with `session/load`).

## Decisions

```
 agent (Claude / OpenCode, sandboxed)
   │  memory_write / memory_delete  (MCP, explicit tool call)
   ▼
 cerbo mcp ──session socket──► cerboid write gate
                                 │ Call::Memory* → applied at once, any permission
                                 ▼
                         vault/<uuid>/page.md + meta.ttl
                                 │ git enabled?
                                 ▼
                         commit of that object's paths only
 session start: cerbo mcp reads memory index ──► server instructions ──► agent
```

```mermaid
flowchart LR
  A[Agent] -- "memory_write / memory_delete" --> M[cerbo mcp]
  M -- socket --> G{cerboid write gate}
  G -- "memory call: no approval" --> F["vault/&lt;uuid&gt;/page.md + meta.ttl"]
  F --> C{git?}
  C -- yes --> K["commit: only this memory"]
  S[Session start] --> I[Memory index] --> M2[MCP instructions] --> A
```

**D1. A new `ObjectType::Memory`, not a page with an extra `rdf:type`.**
A Product page tagged `cerbo:AgentMemory` would need no new type, but then
every page tool, the tree filter and search would have to tell the two apart
by a second class, and an agent could edit memory through `edit_page` under
the page permission. A type of its own keeps memories out of page tools by
construction and gives the filter and the gate one thing to match.
Alternative rejected: Claude's native memory folder bound read-write into the
vault (Claude-only, bypasses the gate, files outside the object layout).

**D2. Class `cerbo:AgentMemory`.** schema.org has no class for an agent's
remembered fact (the nearest, `NoteDigitalDocument`, is already Product).
`rdf.rs` keeps the `cerbo:` namespace for what schema.org lacks, so
`ObjectType::class_iri` returns a `cerbo:` term for Memory. Description is
`schema:description`; kind is `cerbo:memoryKind` with a plain literal.

**D3. Storage: `vault/<uuid>/page.md` + `meta.ttl` + `annotations.ttl`.** The body file keeps the page name `page.md`, so link extraction, the page editor and the file watcher work on memories unchanged.
The body file is named for its type, as `ontology.ttl` and `schema.toml` are,
so a stray `page.md` is never mistaken for a memory. Links are extracted into
`annotations.ttl` by the same code as pages, so backlinks and SPARQL see them.
New memories get the virtual path `Agent memory/`, so turning them on in the
tree shows one folder, not rows at the root.

**D4. The gate lets `Call::MemoryWrite` / `Call::MemoryDelete` through
before the permission match.** They are checked to touch only a Memory
object (an existing uuid must be a Memory; create makes a new one). Under
`read` they are refused like every change (the person's choice, 2026-12-17):
`read` keeps meaning "the agent changes nothing in the vault", at the cost of
no memory in vaults left at the default permission. Reading memory (the
index, `memory_list`, `memory_read`) works under every permission. Approval
stays for everything else. Neither agent asks through ACP
for a `cerbo` tool, so no agent-side card appears either: Claude's generated
`settings.json` allows `mcp__cerbo`, and the OpenCode config
(`sandbox::opencode_config`) allows `cerbo_*`, which covers
`cerbo_memory_write` (OpenCode names an MCP tool `<server>_<tool>`,
`core/src/tool/runtime.ts` `effectiveName`). The only gate is the daemon's,
the same for both agents.

**D5. Commit per memory change, paths limited.** After the write, when the
vault has git, the daemon commits only `vault/<uuid>/` (or the trash folder
it moved to) with a new `Trigger::Memory` and the usual `Cerbo-*` trailers.
Staging only those paths leaves the person's uncommitted work untouched. A
commit failure is reported in the tool result; the file stays written.

**D6. Index through MCP server instructions.** `cerbo mcp` already sends
instructions (`with_instructions`); it appends the index read at start. This
works for Claude and OpenCode without agent-specific prompt plumbing:

- Claude Code puts each MCP server's instructions into its system prompt.
- OpenCode 2.3.0 (the version in use, source checked) reads them with
  `client.getInstructions()` (`core/src/mcp/client.ts`) and adds them to the
  session context as `<mcp_instructions><server name="cerbo">…`
  (`core/src/mcp/instructions.ts`, `core/src/session/context.ts`). It does so
  only for a server with at least one tool its permission rules do not
  deny, which `cerbo_*` = allow satisfies. With the rule `*` = deny the
  `execute` tool is denied, so OpenCode exposes the cerbo tools directly
  (not through Code Mode) and the instructions name them as they are.
- The index is fixed when the MCP server starts. Both agents start it once
  per session, so a memory written in the session is in the next session's
  index; within the session the agent knows it from its own call.

Because the delivery depends on each agent passing server instructions on, a
test checks the cerbo side (the `initialize` answer of `cerbo mcp` holds the
index) and the real-agent check confirms each agent sees it. Limit:
200 lines, the same cut-off Claude uses for `MEMORY.md`, then a line naming
how many were left out. Memories written during a session are known to the
agent from its own calls; the next session gets them in the index.

**D7. Native memory off.** `CLAUDE_CODE_DISABLE_AUTO_MEMORY=1` joins the
Claude variables in `sandbox::agent_env`. OpenCode 2.3.0 has no agent
memory of its own to switch off (its only `memory` module is an in-memory
file-system driver for tests, `core/src/environment/memory.ts`); its sessions
stay in `.local/share/opencode` of the agent home, which is a transcript, not
memory, and is out of scope.

**D8. One-time move by hand.** The five project folders under the Claude
agent home are mapped to vaults by path; each `memory/*.md` (not
`MEMORY.md`) becomes one `memory_write` call with its frontmatter's name,
description and type. Done once after the tools exist; no code ships.

## Risks / Trade-offs

- [An agent fills a vault with noisy memories without asking] → each one is
  a named commit; the index cut-off bounds the prompt; the `memory` guide
  says what is worth saving; the person can delete from the tree.
- [A vault left at the default `read` gets no memory] → the `memory_write`
  error says why, so the agent can tell the person; the `memory` guide says
  the same.
- [Commits on every memory write make history noisy] → they carry
  `Trigger::Memory`, so they can be filtered; squash is the person's choice.
- [Two devices write memories and sync] → memories are separate objects with
  UUID folders, so concurrent writes rarely touch the same files; the
  existing git conflict flow handles the rest.

## Migration Plan

Ship the type, tools and gate; then do D8 by hand once. Rollback: remove the
memory call branch in the gate and the environment variable; memory objects
stay as ordinary files in the vault.
