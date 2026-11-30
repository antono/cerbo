## ADDED Requirements

### Requirement: Vault-owned vocabulary namespace
A vocabulary created in a vault SHALL use the hash namespace of its ontology object: `cerbo:///<ontology-uuid>#` in the vault's files, `cerbo://<vault>/<ontology-uuid>#` in the graph.

#### Scenario: Create a vocabulary
- **WHEN** a vault-owned vocabulary with prefix `my` is created as object `T` in vault `V`
- **THEN** the prefix map SHALL map `my` to `cerbo:///T#`
- **THEN** `[Pie]{my:Recipe}` SHALL index as type `<cerbo://V/T#Recipe>`
