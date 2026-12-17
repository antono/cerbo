# Tasks

## 1. Daemon calls

- [x] 1.1 Add `Call::DatabaseList`, `DatabaseRead`, `DatabaseCreate`, `DatabaseEdit` in `core/src/rpc/mod.rs`, with `vault()`, `is_write` and `action` (`database_create`, `database_edit`); verify with an rpc unit test that the writes are writes with those actions and the reads are not
- [x] 1.2 `ops::database_list`, `database_read`, `database_create`, `database_edit` in cerboid and their read/write dispatch in `server.rs`; `target_page` names the database of an edit; verify with `cargo build -p cerboid`
- [x] 1.3 Approval previews for `DatabaseCreate` and `DatabaseEdit` naming the database, table and change; verify with a cerboid unit test of the summaries

## 2. MCP tools and guides

- [x] 2.1 `database_list`, `database_read`, `database_create`, `database_edit` in `cli/src/mcp.rs`, the writes in `WRITE_TOOLS`, the `edit` object parsed in the shim; verify with MCP end-to-end tests in `cli/tests/daemon_mcp.rs`: tool lists at `read` and `auto`, create, add row, update cell, a bad value refused, an unknown kind refused, delete and restore through `delete_page`/`restore_page`
- [x] 2.2 Describe the tools in `cli/src/guide/usage.md` (reading) and `management.md` (changing, deleting); regenerate the skill files with `UPDATE_SKILL=1 cargo test -p cerbo mcp_guide`; verify `cargo test -p cerbo mcp_guide` passes
- [x] 2.3 Name the tools in `cli/man/cerbo.md`; verify the man page builds with `nix build .#cerbo`

## 3. Integration

- [x] 3.1 Run `cargo test -p cerbo_core -p cerboid -p cerbo` and `cargo clippy` in the dev shell; verify all pass

## Workflow follow-up

- Archive the change after review.
