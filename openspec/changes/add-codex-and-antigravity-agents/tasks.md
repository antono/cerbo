# Tasks

## 1. Core protocol, config and keyring helper

- [x] 1.1 Add `AgentKind::Codex` and `AgentKind::Antigravity` (`codex`, `antigravity` wire names) in `core/src/rpc/mod.rs`, and add `[agent] codex` / `[agent] antigravity` path fields (with docs) in `core/src/agent.rs`; update core tests.
- [x] 1.2 Add a raw secret reader beside the existing OS keyring store in `core` (`read_os_secret` in `core/src/git/credentials.rs`, reusing `keyring-core` / platform stores, no new dependency) and constants/functions for Secret Service service `gemini`, account `antigravity`, with redacted errors and no secret in messages.
- [x] 1.3 Extend `core/src/agent_mcp.rs` exhaustive matches so Codex and Antigravity discover no host MCP servers, with tests (`cargo test -p cerbo-core --lib agent` 28 passed).

## 2. Daemon registry, sandbox and Antigravity token hand-off

- [x] 2.1 In `cerboid/src/agents.rs` add commands (`codex-acp`; `agy acp`), names, login files (Codex `$CODEX_HOME/auth.json`; Antigravity token file + optional keyring check behind a HostEnv flag), `codex_home` on `HostEnv`, registry detection and tests.
- [x] 2.2 In `cerboid/src/sandbox.rs` add `match` arms for Codex/Antigravity in `host_shares`, `login_inside`, `agent_env` (`CODEX_HOME`; `AGY_CLI_FORCE_FILE_TOKEN_STORAGE=1`, `AGY_CLI_DISABLE_AUTO_UPDATE=1`), `prepare_home` and login linking; add unit tests for login paths, env and home preparation.
- [x] 2.3 Add `cerboid/src/antigravity_auth.rs` (registered in `lib.rs`): locate the host token file, seed the agent-home token from keyring secret bytes when missing or older (compare `token.expiry`, mode 0600, no secret in errors), and unit test it with scripted fixtures.
- [x] 2.4 Wire `cerboid/src/sessions/mod.rs`: titles/login hints for Codex/Antigravity, Antigravity session-start login preparation (host file bind or keyring seed, fail with "Antigravity is not signed in" hint when none), include both kinds in `protected_dirs`; add `cerboid/src/server.rs` `private_agent_login_paths` protection for `$CODEX_HOME`/`~/.codex` and `~/.gemini/antigravity-cli` with tests. Also pin the start mode only for the agents that have `default` (OpenCode, Claude), so Codex's `agent` mode starts.
- [x] 2.5 Add daemon integration tests in `cerboid/tests/sessions.rs` with scripted `codex-acp` and `agy` stand-ins (AgentList availability/login, session start with bind and seeded token, unsandboxed path, signed-out errors), and update existing tests if needed (`cargo test -p cerboid --test sessions` 50 passed).

## 3. CLI, desktop UI and docs

- [x] 3.1 CLI: add `Codex` and `Antigravity` to `AgentArg` and mapping; update `cli/src/agent.rs` word mapping, CLI tests, and `cli/man/cerbo.md` (agent list, signing in, sandbox/login paths, agents.toml examples and tutorial page).
- [x] 3.2 Frontend: add `codex` and `antigravity` to `AgentKind`, `AGENT_LABELS`, `AGENT_COMMANDS`, `AGENT_LOGIN_HINTS`, pickers (`AgentPicker`, `EmptyState`), `savedAgent`, and tests (`bunx vitest run src/lib/agent` 201 passed; `bun run check` 0 errors).
- [x] 3.3 Update docs/prose that enumerate supported agents in `cli/man/cerbo.md`, tutorial and UI copy; update existing e2e picker/no-agent expectations and add `e2e/specs/vault/codex-antigravity.e2e.ts` (desktop + phone). Verified with `e2e/run.sh --spec specs/vault/codex-antigravity.e2e.ts` (2 passing) and `agent-panel` + `agent-panel-no-agent` specs (31 + 2 passing).

## 4. Verification and quality gates

- [x] 4.1 Run frontend unit tests (`bunx vitest run src/lib/agent` 201 passed), `bun run check` (0 errors), and targeted cargo suites in the dev shell.
- [x] 4.2 Real-agent verification: started the built `cerbo` daemon in an isolated XDG root with bubblewrap, `codex-acp` 2.9.0 (`nixpkgs#codex-acp`) and `agy` (`antigravity-cli` 1.5.29), using the real host logins (Codex `~/.codex/auth.json`; Antigravity keyring entry seeded into the agent home token file), and ran one real `cerbo agent run --agent codex` and `--agent antigravity` turn each; both answered `OK` with exit 0.
- [x] 4.3 `openspec validate add-codex-and-antigravity-agents` passed; `nix build .#cerboid .#cerbo` and e2e/real checks verified, with limitations noted (new agents get only the session's `cerbo` MCP server; Antigravity's keyring-seeded token file keeps the newer expiry).
