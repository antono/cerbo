## 1. Daemon

- [x] 1.1 `permission::decide`: allow every request under `auto`; drop the tool classification and update module docs and tests
- [x] 1.2 Remove `Call::always_asks` and its use in `server.rs`; ontology import follows the mode
- [x] 1.3 Update comments in `sandbox.rs` that say every command asks
- [x] 1.4 Integration tests: a command and a user MCP tool under `auto` run without a card (`cerboid/tests/sessions.rs`); ontology import under `auto` applies at once, under `approve` asks (`cli/tests/daemon_mcp.rs`)

## 2. App

- [x] 2.1 `auto` hint and widening warning name commands and the user's tools; update `permission.test.ts`
- [x] 2.2 e2e (desktop and phone): the switch-to-auto warning shows the new text

## 3. Gates

- [x] 3.1 `cargo test`, `bun run test`, `nix build .#cerbo .#cerbo-desktop`, affected e2e
- [x] 3.2 Man page (`cli/man/cerbo.md`), ontology guide and `.agents/skills/cerbo-mcp-ontology` updated
