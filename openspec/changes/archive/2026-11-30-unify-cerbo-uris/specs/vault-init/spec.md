## MODIFIED Requirements

### Requirement: Init Command
The system SHALL provide `cerbo init` command that initializes a new vault in the current directory. The command SHALL create `.cerbo/` directory with `objects/`, `ontology-map.json`, `vault.toml` holding a fresh vault id, and bundled ontology objects (Schema.org, FOAF).

#### Scenario: Initialize new vault
- **WHEN** user runs `cerbo init` in an empty directory
- **THEN** `.cerbo/` directory SHALL be created
- **THEN** `.cerbo/objects/` directory SHALL be created
- **THEN** `.cerbo/ontology-map.json` SHALL be created with empty prefixes
- **THEN** `.cerbo/vault.toml` SHALL be created with a v4 UUID in `id`

#### Scenario: Init creates bundled ontologies
- **WHEN** `cerbo init` completes
- **THEN** a Schema.org ontology object SHALL exist in `.cerbo/objects/<uuid>/`
- **THEN** a FOAF ontology object SHALL exist in `.cerbo/objects/<uuid>/`
- **THEN** `ontology-map.json` SHALL map "schema" to Schema.org UUID
- **THEN** `ontology-map.json` SHALL map "foaf" to FOAF UUID
