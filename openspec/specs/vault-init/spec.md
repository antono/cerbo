# Vault Init

## Purpose
Define the `cerbo init` command that creates a new vault (`cerbo.toml`, `vault/`, `trash/` and bundled ontologies) or brings an existing one up to date.

## Requirements

### Requirement: Init Command
The system SHALL provide `cerbo init NAME` that creates the folder `<slug>.cerbo` (see `vault-folder-name`) in the current directory and initializes a full flat-layout vault in it: `cerbo.toml` with a fresh vault id, `vault/`, `trash/`, the bundled ontology objects (Schema.org, FOAF), `.gitignore`, `README.md` with `NAME` as its heading and `AGENTS.md`. It SHALL fail, writing nothing, when `<slug>.cerbo` exists and is not empty, or when the current directory is inside a vault.

#### Scenario: Initialize new vault
- **WHEN** user runs `cerbo init "My Notes"` in `~/Documents`
- **THEN** `~/Documents/my-notes.cerbo/cerbo.toml` holds a v4 UUID in `id`
- **THEN** `~/Documents/my-notes.cerbo/vault/` holds the Schema.org and FOAF ontology objects, mapped as `schema` and `foaf` in `cerbo.toml`
- **THEN** the README block heading is `My Notes`

#### Scenario: Init creates bundled ontologies
- **WHEN** `cerbo init "My Notes"` completes
- **THEN** a Schema.org and a FOAF ontology object exist in `my-notes.cerbo/vault/<uuid>/`
- **THEN** `cerbo.toml` maps `schema` to the Schema.org UUID and `foaf` to the FOAF UUID

#### Scenario: Folder exists
- **WHEN** `~/Documents/my-notes.cerbo/` exists and holds files
- **THEN** `cerbo init "My Notes"` fails naming it, and nothing is written

### Requirement: Idempotent Init
`cerbo init` without `NAME`, run inside a vault, SHALL top up that vault without overwriting existing data. Run outside a vault it SHALL fail, writing nothing, saying that a name is needed.

#### Scenario: Re-run init on existing vault
- **WHEN** user runs `cerbo init` inside `notes.cerbo/`
- **THEN** the command succeeds, existing objects and custom prefixes are kept, and the `.gitignore` entry and guide-file blocks are brought up to date

#### Scenario: Init without a name outside a vault
- **WHEN** user runs `cerbo init` in an empty directory
- **THEN** it fails saying to run `cerbo init NAME`, and nothing is written

