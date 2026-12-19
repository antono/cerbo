## 1. Core and commands

- [x] 1.1 `core::agilo`: `key_hint` in the view, `check_key`, removing an OpenRouter key removes the settings. Verify: cargo unit tests for the hint, the check (local mock server: 200, 401, 404, unreachable) and the removal
- [x] 1.2 `agilo_settings_set` checks a new key first, async with `spawn_blocking`. Verify: `cargo test -p cerbo-desktop` builds and passes

## 2. Panel

- [x] 2.1 `chooseAgent` starts no session for a signed-out agent; `refreshAgents` clears a sign-in error once signed in. Verify: vitest of the store
- [x] 2.2 Form: provider radio group, masked key with trash and confirm, "Checking the key…", auto-save on paste for OpenRouter (`autoSaveKey`). Verify: vitest for `autoSaveKey` and the form helpers
- [x] 2.3 e2e `agilo-agent` desktop and phone: picking Agilo shows no sign-in error; a refused key is not saved; a saved key shows masked; the trash removes it; the radio group shows the choice. Verify: the spec passes
