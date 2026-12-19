## 1. Core

- [x] 1.1 `AgentKind::Agilo` in `core/src/rpc`, `[agent] agilo` in `AgentSection`
- [x] 1.2 `core/src/agilo.rs`: `AgiloSettings`, `path`, `load`, `save` (0600, key kept when empty), tests

## 2. Daemon

- [x] 2.1 Registry: find `cerbo-agilo` (configured, beside the daemon, `PATH`), login file `agilo.toml`
- [x] 2.2 Sandbox and sessions: home, login bind, env, titles, hints, protected dirs for the third kind
- [x] 2.3 `cerboid::agilo`: OpenAI client (SSE, tool-call merge), MCP tool host, prompt conversion, unit tests
- [x] 2.4 `cerbo-agilo` binary: ACP loop, cancel, AGENTS.md system prompt
- [x] 2.5 Integration test: daemon session with Agilo against a mock OpenAI server

## 3. Desktop and CLI

- [x] 3.1 Tauri commands `agilo_settings_get` / `agilo_settings_set`
- [x] 3.2 Frontend: agent kind, labels, picker, the set-up form in the panel and in panel settings
- [x] 3.3 CLI `--agent agilo`, man page
- [x] 3.4 Nix: keep `cerbo-agilo` in the `cerboid` package

## 4. Tests

- [x] 4.1 vitest for the panel view and the form
- [x] 4.2 e2e desktop and phone: set up Agilo and chat with a mock server
