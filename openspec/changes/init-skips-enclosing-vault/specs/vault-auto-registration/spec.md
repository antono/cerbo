## ADDED Requirements

### Requirement: init does not register the enclosing vault
`cerbo init` SHALL NOT auto-register a vault found by the CWD walk-up. It makes a vault in its target folder; the next command run there registers that vault as usual.

#### Scenario: init inside another vault
- **WHEN** `cerbo init` runs in a folder whose ancestor holds a vault not in any registry
- **THEN** the ancestor vault is not added to `vaults.auto.toml`
- **THEN** after a command run in the new vault, `cerbo vault list` shows the new vault only
