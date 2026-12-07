# vault-identity Specification

## Purpose
TBD - created by archiving change unify-cerbo-uris. Update Purpose after archive.

## Requirements

### Requirement: Vault carries its own id
Every vault SHALL hold its id in `.cerbo/vault.toml` as `id = "<uuid>"`. The file SHALL be written atomically and SHALL NOT be git-ignored.

#### Scenario: Init writes the id
- **WHEN** `cerbo init` creates `.cerbo/` in an empty folder
- **THEN** `.cerbo/vault.toml` SHALL exist with a v4 UUID in `id`

#### Scenario: Init leaves an existing id alone
- **WHEN** `cerbo init` runs in a folder whose `.cerbo/vault.toml` already has an id
- **THEN** the file SHALL be unchanged

### Requirement: Registry id is the vault's own id
Registering a vault (manually or by auto-registration) SHALL use the id from its `.cerbo/vault.toml`. A vault with `.cerbo/` but no `vault.toml` SHALL get one written at registration. If the folder is already registered, the file SHALL carry the existing registry id; otherwise it SHALL carry a fresh v4 UUID.

#### Scenario: Same vault, same id on two machines
- **WHEN** a vault whose `vault.toml` has id `X` is registered on two machines
- **THEN** both registries SHALL list it with id `X`

#### Scenario: Registered vault without the file
- **WHEN** a registered vault with id `R` has no `.cerbo/vault.toml` and is opened or listed
- **THEN** `.cerbo/vault.toml` SHALL be written with `id = "R"`

#### Scenario: A copy cannot be registered next to its original
- **WHEN** folder B holds a copy of registered vault A, with the same `vault.toml` id, and B is registered
- **THEN** registration SHALL fail with an error naming both folders and SHALL NOT change either registry
