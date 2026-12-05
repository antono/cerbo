# Spec Delta

## MODIFIED Requirements

### Requirement: Init Command
The system SHALL provide `cerbo init` command that initializes a new vault in the current directory. The command SHALL create `cerbo.toml` holding a fresh vault id and empty `[prefixes]`, the `vault/` directory with bundled ontology objects (Schema.org, FOAF), `trash/`, and `README.md` and `AGENTS.md` with their Cerbo blocks.

#### Scenario: Initialize new vault
- **WHEN** user runs `cerbo init` in an empty directory
- **THEN** `cerbo.toml` SHALL be created with a v4 UUID in `id`
- **THEN** `vault/` directory SHALL be created
- **THEN** `README.md` and `AGENTS.md` SHALL be created, each holding a Cerbo block
- **THEN** no `.cerbo/` directory SHALL be created

#### Scenario: Init creates bundled ontologies
- **WHEN** `cerbo init` completes
- **THEN** a Schema.org ontology object SHALL exist in `vault/<uuid>/`
- **THEN** a FOAF ontology object SHALL exist in `vault/<uuid>/`
- **THEN** `[prefixes.schema]` in `cerbo.toml` SHALL map "schema" to the Schema.org UUID
- **THEN** `[prefixes.foaf]` in `cerbo.toml` SHALL map "foaf" to the FOAF UUID

### Requirement: Idempotent Init
The `cerbo init` command SHALL be idempotent. Running it on an already-initialized vault SHALL NOT overwrite existing data. Running it on a folder with the old `.cerbo/` layout SHALL fail and point to `cerbo migrate`.

#### Scenario: Re-run init on existing vault
- **WHEN** user runs `cerbo init` on a directory with existing `cerbo.toml`
- **THEN** the command SHALL succeed without error
- **THEN** existing objects SHALL NOT be deleted
- **THEN** existing `[prefixes]` in `cerbo.toml` SHALL NOT be overwritten (preserve custom prefixes)

#### Scenario: Init on the old layout
- **WHEN** user runs `cerbo init` in a directory that holds `.cerbo/` and no `cerbo.toml`
- **THEN** the command SHALL fail with an error that names `cerbo migrate`, and SHALL change nothing
