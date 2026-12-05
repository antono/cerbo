# Spec Delta

## MODIFIED Requirements

### Requirement: Storage model described
The man page SHALL include a brief description of the UUID-based storage model.

#### Scenario: STORAGE section exists
- **WHEN** the man page is viewed
- **THEN** a `STORAGE` section SHALL describe the vault layout (`cerbo.toml`, `vault/`, `trash/`, `README.md`, `AGENTS.md`) and UUID-based object storage

#### Scenario: Storage description covers key concepts
- **WHEN** the STORAGE section is read
- **THEN** it SHALL mention: Vaults, Objects (with UUIDs), Pages (page.md + meta.ttl), Links (cerbo://uuid format), and Annotations
