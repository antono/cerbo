# Spec Delta

## MODIFIED Requirements

### Requirement: Auto-register CWD-discovered vault
When the CWD walk-up finds a vault root that is not present in either the manual registry (`vaults.toml`) or the auto registry (`vaults.auto.toml`), the system SHALL silently record it in `vaults.auto.toml` with a generated ID and a name derived from the directory name. This registration SHALL be idempotent: if the vault path is already in `vaults.auto.toml`, no write occurs.

#### Scenario: New vault discovered from CWD
- **WHEN** the CLI starts and CWD walk-up finds a `cerbo.toml` directory not in any registry
- **THEN** the vault is added to `vaults.auto.toml` with a new UUID and name from the directory
- **THEN** no warning or output is produced
- **THEN** subsequent invocations do not add duplicate entries

#### Scenario: Already auto-registered vault
- **WHEN** the CLI starts and the discovered vault is already in `vaults.auto.toml`
- **THEN** no write occurs and the existing entry is unchanged

#### Scenario: Already manually registered vault
- **WHEN** the discovered vault path is in `vaults.toml`
- **THEN** no auto-registration occurs
