## 1. Daemon

- [x] 1.1 `AgentChoice`, `SessionEventBody::Options`, `SessionInfo.choices`, the `SessionOptionSet`, `AgentOptions`, `AgentDefaultsSet` calls (core rpc)
- [x] 1.2 `AcpClient::set_config_option`; choices from `configOptions` and `config_option_update`
- [x] 1.3 `agent-defaults.toml` and `agent-choices.toml`; defaults applied at start
- [x] 1.4 The calls served; fake ACP agent answers `session/set_config_option`; Rust tests

## 2. Agilo

- [x] 2.1 `Client::models()`, effort in the request body (OpenRouter and others)
- [x] 2.2 `configOptions` in `session/new`, `session/set_config_option`; tests

## 3. App

- [x] 3.1 Tauri commands for the new calls
- [x] 3.2 `ModelChoice` combobox (shadcn-svelte popover + command)
- [x] 3.3 Session header choices; settings defaults section; store and vitest
- [x] 3.4 Agilo form: OpenRouter (key only) and Other API

## 4. Checks

- [x] 4.1 e2e desktop and phone: header choices, defaults, the OpenRouter form
- [x] 4.2 cargo tests, clippy, vitest, `bun run check`, nix builds
