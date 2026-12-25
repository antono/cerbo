# vault-identity Specification

## Purpose
TBD - created by archiving change unify-cerbo-uris. Update Purpose after archive.

## Requirements

### Requirement: Vault carries its own id
Every vault SHALL hold its id in `cerbo.toml` at the vault root as `id = "<uuid>"`. The file SHALL be written atomically and SHALL NOT be git-ignored.

#### Scenario: Init writes the id
- **WHEN** `cerbo init NAME` creates a new vault
- **THEN** its `cerbo.toml` SHALL exist with a v4 UUID in `id`

#### Scenario: Init leaves an existing id alone
- **WHEN** `cerbo init` runs in a vault whose `cerbo.toml` already has an id
- **THEN** the file SHALL be unchanged

### Requirement: Registry id is the vault's own id
Registering a vault (manually or by auto-registration) SHALL use the id from its `cerbo.toml`. A folder with `vault/` but no `cerbo.toml` SHALL get one written at registration, carrying the existing registry id if the folder is already in a registry, else a fresh v4 UUID. A `cerbo.toml` that does not parse or has no `id` SHALL be an error naming the file. A folder with the old `.cerbo/` layout SHALL NOT be registered; the error SHALL point to `cerbo migrate`.

#### Scenario: Same vault, same id on two machines
- **WHEN** a vault whose `cerbo.toml` has id `X` is registered on two machines
- **THEN** both registries SHALL list it with id `X`

#### Scenario: Registered vault without the file
- **WHEN** a registered vault with id `R` has `vault/` but no `cerbo.toml` and is listed
- **THEN** `cerbo.toml` SHALL be written with `id = "R"`

#### Scenario: A copy cannot be registered next to its original
- **WHEN** folder B holds a copy of registered vault A, with the same `cerbo.toml` id, and B is registered
- **THEN** registration SHALL fail with an error naming both folders and SHALL NOT change either registry
