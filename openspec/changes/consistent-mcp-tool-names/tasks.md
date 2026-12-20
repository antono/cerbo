## 1. Rule

- [x] 1.1 Add an "MCP tool naming" section to `CLAUDE.md`: `<object>_<verb>`, the verb table, `update` vs `edit`, no aliases. Verify: section present.

## 2. Server

- [x] 2.1 Rename the tool methods in `cerboid/src/mcp/mod.rs`, `WRITE_TOOLS`, tool descriptions and `instructions()`. Verify: `cargo test -p cerboid` unit tests pass.
- [x] 2.2 Memory version: `memory_read` returns `version`; `Call::MemoryWrite` gains `base_version` (protocol bump); the daemon refuses a stale one with a conflict. Verify: unit/integration test of update, stale update, update of a non-memory.
- [x] 2.3 Replace `memory_write` with `memory_create` and `memory_update`. Verify: `cerboid/tests/memory.rs` passes.

## 3. Texts

- [x] 3.1 Guides (`cerboid/src/mcp/guide/*.md`, `guide.rs`), vault guide (`core/src/guide.rs`, `test-vault/AGENTS.md`), skills (`.agents/skills/cerbo-*`), `cli/man/cerbo.md`, `docs/`, `README.md`. Verify: no old MCP name left outside `openspec/changes` (grep).

## 4. Tests

- [x] 4.1 Update `cli/tests/daemon_mcp.rs`, `cli/tests/agent_cli.rs`, `cerboid/tests/*` and e2e specs that call MCP tools by name; add a test that the old names are not listed. Verify: `cargo test` for cerboid and cli; affected e2e specs pass with `nix build .#cerbo-desktop`.
