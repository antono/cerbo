# Vault Init

## Purpose
Define the `cerbo init` command that creates a new vault (`cerbo.toml`, `vault/`, `trash/` and bundled ontologies) or brings an existing one up to date.

## Requirements

### Requirement: Init Command
The system SHALL provide `cerbo init NAME`, which creates a new vault in `./<slug>.cerbo/` (see `vault-storage` for the slug). The vault SHALL get `cerbo.toml` with a fresh vault id, the `vault/` and `trash/` directories, the bundled ontology objects (Schema.org, FOAF), a `.gitignore` line `/cerbo/`, and the Cerbo blocks of `README.md` and `AGENTS.md`. The ontologies are fetched over the network; a failed fetch SHALL be a warning, not an error. The command SHALL refuse a target folder that holds anything but `.git`, and SHALL refuse to create a vault inside another vault. Without `NAME`, `cerbo init` SHALL only bring the vault around the current directory up to date, and SHALL fail outside a vault.

#### Scenario: Initialize new vault
- **WHEN** user runs `cerbo init "My Notes"` in a directory that is not in a vault
- **THEN** `my-notes.cerbo/` SHALL be created
- **THEN** `my-notes.cerbo/cerbo.toml` SHALL hold a v4 UUID in `id`
- **THEN** `my-notes.cerbo/vault/` and `my-notes.cerbo/trash/` SHALL be created

#### Scenario: Init creates bundled ontologies
- **WHEN** `cerbo init NAME` completes with the network available
- **THEN** a Schema.org ontology object SHALL exist in `vault/<uuid>/`
- **THEN** a FOAF ontology object SHALL exist in `vault/<uuid>/`
- **THEN** `[prefixes.schema]` in `cerbo.toml` SHALL name the Schema.org UUID
- **THEN** `[prefixes.foaf]` in `cerbo.toml` SHALL name the FOAF UUID

#### Scenario: Init without a name outside a vault
- **WHEN** user runs `cerbo init` in a directory with no vault around it
- **THEN** the command SHALL exit non-zero and say to run `cerbo init NAME`
- **THEN** nothing SHALL be written

### Requirement: Idempotent Init
The `cerbo init` command SHALL be idempotent. Running it on an already-initialized vault SHALL NOT overwrite existing data.

#### Scenario: Re-run init on existing vault
- **WHEN** user runs `cerbo init` inside an existing vault
- **THEN** the command SHALL succeed and report that the vault is already initialized
- **THEN** existing objects SHALL NOT be deleted
- **THEN** existing `[prefixes.*]` tables in `cerbo.toml` SHALL NOT be overwritten
