## MODIFIED Requirements

### Requirement: Common prefixes are predeclared

Queries SHALL be able to use, without declaring them, the prefixes `cerbo:` (`cerbo://system/ontology/`), every built-in well-known prefix (including `schema:` as `https://schema.org/`, `rdf:`, `rdfs:` and `xsd:`), and every prefix in the vault's `ontology-map.json`. A vault map entry SHALL override a built-in prefix, and a `PREFIX` declared in the query SHALL override both.

#### Scenario: Undeclared cerbo prefix
- **WHEN** a query uses `schema:name` without a `PREFIX` line
- **THEN** the query SHALL run with `cerbo:` resolved to `cerbo://system/ontology/`

#### Scenario: schema prefix is schema.org
- **WHEN** a query uses `?a a schema:Place` without a `PREFIX` line
- **THEN** `schema:Place` SHALL resolve to `https://schema.org/Place`

#### Scenario: Vault map prefix
- **WHEN** the vault's map maps `ex` to `https://example.org/vocab#` and a query uses `ex:Person`
- **THEN** `ex:Person` SHALL resolve to `https://example.org/vocab#Person`
