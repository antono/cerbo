# Design

## Context

See `proposal.md` for motivation. Cerbo's OpenCode integration today assumes OpenCode 1's `~/.local/share/opencode/auth.json`:

- `cerboid/src/agents.rs` (`login_file`, `AgentEntry::info`) sets `logged_in = login_file.is_file()`.
- `cerboid/src/sessions/mod.rs` (`create`) refuses `logged_in == Some(false)`, and otherwise passes `login_file` into `SessionSpec`.
- `cerboid/src/sandbox.rs` bind-mounts that single file at `/home/agent/.local/share/opencode/auth.json` (or symlinks it into `agent_home` when `sandbox = "none"`), keeping `agent_home`'s `opencode.db` — where OpenCode 2 keeps its ACP sessions — private per Cerbo agent.

OpenCode 2 (verified on installed OpenCode 2.3.0) stores credentials in SQLite `opencode.db` (table `credential`, columns `id`, `integration_id`, `label`, `value`, `active`, `time_created`, `time_updated`); legacy `auth.json` is read only by a one-time migration `20260805200742_import_legacy_credentials` recorded in `migration`, which skips `integration_id` rows already present. MCP OAuth logins also live in `credential`, with `integration_id = "mcp_" + <16 hex of sha1>` and `metadata.source = "mcp"`.

OpenCode 2 also ships official non-interactive credential commands (`opencode auth export [target]` and `opencode auth import [file]`, reading stdin when `file` is omitted) with global `--standalone` ("Run with a private server instead of the background service"). Verified behaviour on OpenCode 2.3.0:

- `opencode auth export --standalone` prints a JSON array of `{ "id", "integrationID", "label", "active", "value" }` objects (never touching the shared background service on port 49374 when `--standalone` is passed), taking ~0.3–0.5 s.
- `opencode auth import --standalone` creates/migrates `opencode.db` itself (so we never create or migrate its schema), imports new IDs with `active = true`, and skips IDs already present (`Imported N credentials, skipped M already present`), taking ~0.8 s.
- `opencode acp` itself starts its own private standalone server (`serve --stdio --port 0`), so it does not depend on the user's background service port inside or outside the sandbox.

Sources:

- OpenCode CLI reference (`--standalone`, background service, paths): https://opencode.ai/docs/cli/ and https://opencode.ai/docs/cli/#background-service
- OpenCode ACP reference: https://opencode.ai/docs/acp/
- Local verification: `opencode acp --help`, `opencode auth export --help`, `opencode auth import --help`, `opencode debug paths db`, scratch-directory runs of `auth export`/`auth import`, and inspection of OpenCode 2.3.0's bundled `import_legacy_credentials` and `Credential` store code.

## Goals / Non-Goals

**Goals:**

- Recognise OpenCode 2 logins without `auth.json` and show the chat UI instead of a false "not signed in" screen.
- Deliver stored model credentials into the agent's own `opencode.db` before `opencode acp` starts, without new Cargo dependencies and without coupling Cerbo to OpenCode's internal SQLite schema or migration IDs.
- Keep OpenCode 1 (`auth.json`) and existing scripted-agent tests working unchanged.
- Keep the host's `opencode.db` out of the sandbox and out of reach of host file tools.

**Non-Goals:**

- Live two-way synchronisation of OAuth refresh tokens between the host DB and an already-running agent's DB.
- Importing arbitrary host `provider`/`providers` config blocks, MCP credentials or custom model lists (existing `agent-mcp-switches` and `AgentOptions` behaviour is unchanged).
- Linking a SQLite library into `cerboid` or changing `Cargo.lock` / Nix dependency builds.

## Decisions

### D1: Keep `logged_in` a filesystem check; verify credentials at session start

`AgentEntry::info()` sets OpenCode's `logged_in` to `Some(true)` when `login_file` is a file or its sibling `opencode.db` (`login_file.with_file_name("opencode.db")`) is a file of length > 0; `Some(false)` when neither exists (or `login_file` is `None` → `None`, as today). A non-empty SQLite file is always larger than 0 bytes, and `opencode --version` does not create `opencode.db` (verified in `_probe`), so `opencode.db` presence means OpenCode's storage ran.

Rationale: `agent_list` re-runs detection every call (`registry(true)`), and tests point `opencode` at `fake-acp-agent`, which only understands `--version` and ACP. Spawning `auth export` inside `info()` would slow every `agent_list` by ~0.4 s and require changing fake-agent behaviour. Like today's `"{}"` in `auth.json` (treated as `logged_in == true`), an empty-of-models `opencode.db` is caught at `create` before any session record is written.

Alternatives considered: shelling out to `opencode auth list` in `detect_in` (slow, breaks scripted test agents); parsing `opencode.db` pages or linking `rusqlite` (new C/Rust dependency, schema coupling, Android build surface).

### D2: Hand off OpenCode 2 credentials through `auth export` → filter → `auth import`

Add `cerboid/src/opencode_auth.rs` with two small helpers over a shared bounded runner (modelled on `agents::probe_version`, but reading both `stdout` and `stderr` on threads so a full stderr pipe can never deadlock, killing on timeout, and writing stdin via a thread when importing):

- `export_model_credentials(binary, host: &HostEnv, scratch: &Path, timeout) -> Result<Option<Value>, String>`:
  Runs `binary auth export --standalone` with `env_clear()` and:
  - `XDG_DATA_HOME` = `host.data_home()` (real OpenCode data dir: where `opencode.db` / legacy `auth.json` live);
  - `XDG_CONFIG_HOME` = `scratch/.config` (created empty: user's global `opencode.json`, plugins and MCP servers are not loaded);
  - `XDG_STATE_HOME`, `XDG_CACHE_HOME` = `scratch/.local/state`, `scratch/.cache` (no writes into the user's state/cache);
  - `HOME` = `host.home` (fallback for XDG lookup), `PATH` = `host.path` (so Nix wrappers / sub-spawns find their tools);
  - `OPENCODE_DISABLE_AUTOUPDATE=1`, `OPENCODE_DISABLE_PROJECT_CONFIG=1`, `OPENCODE_DISABLE_CLAUDE_CODE=1`, `OPENCODE_CONFIG_CONTENT="{}"`, `current_dir(scratch)`, stdin null.

  If the process exits 0 and stdout parses as `Value::Array`, return `Some(filtered)` where items whose `integrationID` is a string starting with `"mcp_"` are removed. Any other outcome (non-zero exit such as OpenCode 1's unknown subcommand, empty/non-JSON stdout, timeout) returns `Ok(None)` so the caller can fall back to `auth.json`. `scratch` is `<data>/cerbo/agents/_probe/opencode` (the existing probe scratch home).

- `import_into_agent_home(binary, agent_home: &Path, host_path: Option<&OsString>, creds: &Value, timeout) -> Result<(), String>`:
  Ensures `agent_home/.local/share/opencode` and `agent_home/.config` exist, then runs `binary auth import --standalone` with `env_clear()`, `HOME` = `agent_home` and all four `XDG_*_HOME`/`XDG_*` variables pointing inside `agent_home` (identical to `sandbox::agent_env` for the sandboxed process: `XDG_CONFIG_HOME=.config`, `XDG_DATA_HOME=.local/share`, `XDG_STATE_HOME=.local/state`, `XDG_CACHE_HOME=.cache`), `PATH` from `host_path` (or minimal system dirs), the same `OPENCODE_DISABLE_*` and `OPENCODE_CONFIG_CONTENT="{}"` switches, `current_dir(agent_home)`, and `creds` JSON on stdin.

Timeout for each subprocess: 15 s (both are ~0.3–0.8 s locally; the margin absorbs cold starts without hanging session creation forever). Both run inside `tokio::task::spawn_blocking` from `sessions::Manager::create`.

Session flow in `Manager::create` for `AgentKind::Opencode`, after `prepare_home` and before `sandbox::plan`:

```text
export_model_credentials(...) ──► Ok(Some(creds)) and creds non-empty?
   │ yes                                      │ no (empty model creds)
   ▼                                          ▼
auth import into agent_home          auth.json exists?
   │                                   │ yes ──► legacy spec.login_file (bind/symlink)
   ▼ ok                                ▼ no  ──► Err("OpenCode is not signed in: ...")
spec.login_file = None                (no session record)
   │
   ▼ err
Err("cannot import OpenCode credentials: ...")  (no session record)

export returned None (unsupported / failed):
   auth.json is a file? ── yes ──► legacy spec.login_file
                        └─ no  ──► Err("OpenCode is not signed in: ...")
```

`spec.login_file = None` when `auth import` succeeded means `sandbox.rs` binds nothing and links nothing: the agent reads its credentials from its own `agent_home/.local/share/opencode/opencode.db` inside the sandbox, and its ACP session database stays private to Cerbo. Existing `login_file` in `AgentEntry` stays `Some(.../auth.json)` so `protected_dirs()` continues to guard the whole `~/.local/share/opencode/` directory against vault overlap.

Alternatives considered:

- Writing `auth.json` into `agent_home` instead of `auth import`: only works once per DB because OpenCode's legacy import is a recorded migration; later key changes or re-logins would be ignored.
- Writing `credential` rows directly with `rusqlite`: couples us to OpenCode's table schema and `value` union (`key`, `oauth`, configuration-carrying `NX` variant), cannot safely pre-create a DB before OpenCode's 59 migrations run, and adds a native dependency to Nix and Android builds.
- Bind-mounting host `opencode.db`: leaks all user sessions/projects to the agent, mixes Cerbo ACP sessions into the host DB, and risks cross-process job/scheduler interference.

### D3: Protect all of `$XDG_DATA_HOME/opencode/` from host file tools

In `server.rs` `host_guard`, replace `protected.push(data.join("opencode/auth.json"))` with `protected.push(data.join("opencode"))`. `Guard::never_reachable` already checks both `real.starts_with(protected)` and `protected.starts_with(real)`, and listing `$XDG_DATA_HOME` was already refused because of the protected `auth.json` child; this extends protection to `opencode.db`, `-wal`, `-shm` and any future credential files without newly blocking `$XDG_DATA_HOME` itself.

### D4: No RPC or UI changes

`AgentInfo.logged_in` already drives `panelView` (`not_logged_in` vs `ready`) and `EmptyState.svelte`. With `logged_in == true` for an `opencode.db` login, the desktop panel shows the composer and `session_create` starts OpenCode. If credentials turn out to be absent or import fails, the existing `CODE_FAILED` message (`"OpenCode is not signed in: run \`opencode auth login\` in a terminal"` or an import error) is shown by the existing error handling (`SIGN_IN_ERROR` matches `"is not signed in"`).

## Risks / Trade-offs

- [OAuth refresh-token rotation between two independent DBs] → Host OAuth token refreshes and sandbox refreshes write to separate `opencode.db` files. `auth import`'s skip-if-present rule never clobbers a token the agent refreshed mid-session, and re-running `opencode auth login` on the host creates a new `cred_` ID which is imported and activated on the next session. Documented limitation for OAuth subscriptions; API-key credentials (such as `opencode-go`) do not rotate.
- [OpenCode channel / `OPENCODE_DB` override changes the DB filename] → `opencode debug paths db` honours `OPENCODE_DB`, so a custom `OPENCODE_DB` on the host would not be named `opencode.db`. Mitigation: `logged_in` still covers `auth.json`; default `opencode.db` covers standard OpenCode 2 installs. Reading `OPENCODE_DB` is intentionally out of scope unless needed later.
- [Slow or hanging `auth export`/`auth import`] → Hard 15 s timeout, `kill` + `wait` on expiry, threads draining stdout/stderr, `env_clear()` with explicit minimal env so no daemon secrets (`OPENCODE_PASSWORD`, SSH agent sockets beyond existing shares, etc.) leak into helper processes.
- [Scripts or older OpenCode lacking `auth export`] → `Ok(None)` fallback to `auth.json` preserves OpenCode 1 and every existing fake-agent test.

## Migration Plan

1. Land the `cerboid` change and man page update with tests (`cargo test -p cerboid`, `nix build .#cerboid` or `.#cerbo` per repo flake outputs).
2. Existing users need no data migration: Cerbo only reads host `opencode.db` via `opencode auth export` and writes into its own `agent_home` OpenCode store. Any old `agent_home/.local/share/opencode/auth.json` symlink left from an earlier unsandboxed run is ignored by OpenCode 2 once its DB exists (and harmless on a fresh DB because `auth import` has already inserted the same `integration_id`s, which the legacy migration skips).
3. Rollback: revert to the previous `cerboid` package; the agent home's `opencode.db` is private to Cerbo and does not affect the host OpenCode installation.
