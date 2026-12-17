# Tasks

## 1. Memory object in core

- [x] 1.1 Add `ObjectType::Memory` with class `cerbo:AgentMemory` (`as_str`, `class_iri`, `from_class_iri`, every `match` on `ObjectType`); verify with a `core` unit test that `meta.ttl` round-trips the type
- [x] 1.2 Memory read/write/list in `core` (`vault/<uuid>/page.md`, `meta.ttl` with title, `schema:description`, `cerbo:memoryKind`, virtual path `Agent memory/`); validate kind, non-empty title, one-line description; verify with unit tests for create, update keeps uuid/created, and each refusal
- [x] 1.3 Extract links of a memory's `page.md` into `annotations.ttl` like pages; verify with a test that a page's backlinks include a memory linking to it
- [x] 1.4 Keep memories out of page listings, text and semantic search and page tools; verify with a test that `list_pages` and `search_text` skip a memory whose text matches
- [x] 1.5 Commit limited to one object's paths with `Trigger::Memory`; verify with a git test that uncommitted page edits stay uncommitted after a memory commit, and that the message carries `Cerbo-*` trailers

## 2. Daemon gate and agent environment

- [x] 2.1 `Call::MemoryWrite` / `Call::MemoryDelete` RPC calls, applied at once under `approve` and `auto`, refused under `read` with a read-only error, refused when the uuid is not a Memory; verify with `cerboid` tests for each permission and for a page uuid
- [x] 2.2 Commit after each applied memory call when the vault has git; tool result reports a commit failure; verify with a `cerboid` test on a git vault
- [x] 2.3 Guard that neither agent asks for the memory tools itself: verify with unit tests that `sandbox::opencode_config` allows `cerbo_memory_write` / `cerbo_memory_delete` (rule order: `*` deny, `cerbo_*` allow) and that `claude_settings` allows `mcp__cerbo`, so the daemon is the only gate for both agents
- [x] 2.4 `CLAUDE_CODE_DISABLE_AUTO_MEMORY=1` in the Claude agent's environment only; verify with sandbox tests on `bwrap_args` that the Claude launch has it and the OpenCode launch does not

## 3. MCP tools and index

- [x] 3.1 `memory_list`, `memory_read`, `memory_write`, `memory_delete` in `cerbo mcp`; verify with MCP tests through a session socket, including the bad-kind error text
- [x] 3.2 Memory index in the server instructions (grouped by kind, 200-line cut-off with the left-out count); verify with a test that reads the `initialize` answer of `cerbo mcp` (`instructions` field) for an empty vault, three memories, and (unit test of `memory_index`) the cut-off over a lowered limit
- [x] 3.3 `memory` topic of the `guide` tool (kinds, what to save, what not); update `AGENTS_BLOCK` in `core/src/guide.rs` to mention memories; verify with the guide tests
- [x] 3.4 A new skill `cerbo-mcp-memory`, generated from the `memory` guide like the other cerbo MCP skills; verify with the skill-file test

- [ ] 3.5 Both agents end to end, by hand in the desktop app (needs a logged-in agent, so not in CI): in a vault with one memory, start a session with Claude and one with OpenCode; in each ask "which memories do you have about this vault?" and then "remember that <fact>"; verify each answers from the index without calling `memory_list`, writes with `memory_write` without an approval card, and the vault gets one commit per write
- [ ] 3.6 Extend the ignored real-agent smoke tests (`cerboid/tests/real_agents.rs`) for both kinds: the agent's MCP server list includes `cerbo` with its memory tools, and for Claude no file appears under the agent home's `projects/*/memory/`; verify by running them with `CERBO_REAL_CLAUDE_ACP` and `CERBO_REAL_OPENCODE`

## 4. Desktop UI

- [x] 4.1 Memory icon and label, tree type filter hides memories by default, a memory opens in the page editor; verify with frontend unit tests for the filter default and `object-label`
- [x] 4.2 e2e: memories hidden, turned on, opened, on desktop and on a phone-sized window (`asPhone()`, `expectOnScreen()` for the filter option and the row); verify by running the e2e spec after `nix build .#cerbo-desktop`

## 5. One-time move of existing memory

- [ ] 5.1 By hand, no code: map each `~/.local/share/cerbo/agents/claude/home/.claude/projects/*` folder to its vault by path, write each `memory/*.md` (not `MEMORY.md`) with `memory_write`; verify with `memory_list` in each vault and a commit per memory, then ask before removing the old folders

## Workflow follow-up

- Archive the change with `openspec archive add-agent-memory-object` after implementation.
