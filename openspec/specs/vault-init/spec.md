# Vault Init

## Purpose
Define the `cerbo init` command that initializes a new vault with `.cerbo/` directory and bundled ontologies.

## Requirements

### Requirement: Init Command
The system SHALL provide `cerbo init` command that initializes a new vault in the current directory. The command SHALL create `.cerbo/` directory with `objects/`, `ontology-map.toml`, `vault.toml` holding a fresh vault id, and bundled ontology objects (Schema.org, FOAF).

#### Scenario: Initialize new vault
- **WHEN** user runs `cerbo init` in an empty directory
- **THEN** `.cerbo/` directory SHALL be created
- **THEN** `.cerbo/objects/` directory SHALL be created
- **THEN** `.cerbo/ontology-map.toml` SHALL be created with empty prefixes
- **THEN** `.cerbo/vault.toml` SHALL be created with a v4 UUID in `id`

#### Scenario: Init creates bundled ontologies
- **WHEN** `cerbo init` completes
- **THEN** a Schema.org ontology object SHALL exist in `.cerbo/objects/<uuid>/`
- **THEN** a FOAF ontology object SHALL exist in `.cerbo/objects/<uuid>/`
- **THEN** `ontology-map.toml` SHALL map "schema" to Schema.org UUID
- **THEN** `ontology-map.toml` SHALL map "foaf" to FOAF UUID

### Requirement: Idempotent Init
The `cerbo init` command SHALL be idempotent. Running it on an already-initialized vault SHALL NOT overwrite existing data.

#### Scenario: Re-run init on existing vault
- **WHEN** user runs `cerbo init` on a directory with existing `.cerbo/`
- **THEN** the command SHALL succeed without error
- **THEN** existing objects SHALL NOT be deleted
- **THEN** existing `ontology-map.toml` SHALL NOT be overwritten (preserve custom prefixes)
