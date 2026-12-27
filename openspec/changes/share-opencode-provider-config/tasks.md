# Tasks

## 1. Provider config extraction and agent-home file

- [x] 1.1 In `cerboid/src/opencode_auth.rs`, add functions to read only the `provider`/`providers` sections of the host `opencode.json`, resolve `{file:...}` references to file content, detect whether provider config is present, and write/remove the agent home's `opencode.json` owner-only (0600)
- [x] 1.2 Add unit tests in `opencode_auth.rs` for filtering/resolution, missing file refs, absent config, permissions/removal, and `prepare_login` accepting provider-only login

## 2. Login detection and session flow

- [x] 2.1 In `cerboid/src/agents.rs`, record OpenCode provider config in `AgentEntry` and count it in `logged_in`, with a unit test
- [x] 2.2 Add a daemon integration test in `cerboid/tests/sessions.rs` (sandboxed and unsandboxed) proving provider-only login appears signed in, starts a session, writes the resolved provider config into the agent home and drops mcp/plugin
- [x] 2.3 In `cerboid/src/opencode_auth.rs`, clear stored agent-home credentials for providers whose config has an explicit API key via `opencode auth export/logout --standalone`, with a unit test; seed a stale credential in the real OpenCode sandbox test

## 3. E2E and real-agent coverage

- [x] 3.1 Extend `e2e/session.ts` for `*opencode-provider*` specs (host `opencode.json` with a file-backed key, no `auth.json`) and add `e2e/specs/vault/agent-opencode-provider.e2e.ts` covering desktop and phone session start plus the agent-home config
- [x] 3.2 Add an ignored real-OpenCode test in `cerboid/tests/real_agents.rs` proving the prepared provider config works with real `opencode acp` in the sandbox

## 4. Docs, validation and deployment

- [x] 4.1 Update `cli/man/cerbo.md` for provider config sharing
- [x] 4.2 Run targeted Rust tests, `nix build .#cerboid .#cerbo`, e2e spec, OpenSpec validation (lib 159, sessions opencode 5, real OpenCode sandbox turn passed, e2e `agent-opencode-provider` 2 passing, OpenSpec strict valid; `nix build .#cerbo .#cerboid .#cerbo-desktop` in progress at commit time)
- [ ] 4.3 Commit and push cerbo (main and the tracked agent branch), update the-flake cerbo input, switch with `nh home switch --no-rom`, verify live `opencode acp` turn, commit and push the-flake
