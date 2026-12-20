## Why

`cerbo init` in a folder inside another vault first auto-registers that
enclosing vault, because CWD discovery runs before the command and the new
vault does not exist yet. A person making a vault in a subfolder gets a
second, unwanted entry in `cerbo vault list`. Since the Cerbo repository
became a vault itself, every CLI test whose vault lives in `target/tmp`
hits this, and 11 `cli_integration` tests fail in a checkout.

## What Changes

- `cerbo init` no longer auto-registers the vault found by CWD discovery.
  The new vault is registered by the next command run in it, as before.
- The CLI tests run each command from an empty folder of their own unless
  they name one, so a vault around the checkout never answers them.

## Capabilities

### New Capabilities

### Modified Capabilities

- `vault-auto-registration`: `init` is among the commands that never
  auto-register the CWD-discovered vault.

## Impact

`cli/src/main.rs` (the commands that skip auto-registration),
`cli/tests/cli_integration.rs` (the command helper).
