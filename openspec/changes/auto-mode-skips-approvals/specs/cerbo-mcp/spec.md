## MODIFIED Requirements

### Requirement: Ontology import always asks

The server SHALL offer a write tool that fetches an ontology file from an address and stores it as an Ontology object, optionally registering a prefix and namespace given together. It SHALL accept only http and https addresses and limit the size and the time of the fetch. Under `approve` it SHALL wait for a person's approval showing the address; under `auto` it SHALL apply without asking, like any other write. A bad address, a prefix in use or an invalid namespace SHALL be refused before anyone is asked.

#### Scenario: Auto vault imports at once
- **WHEN** the vault is `auto` and the agent imports an ontology
- **THEN** the ontology SHALL be stored without an approval request

#### Scenario: Approve vault asks
- **WHEN** the vault is `approve` and the agent imports an ontology
- **THEN** a person SHALL be asked, and a rejection SHALL leave the vault unchanged

#### Scenario: Local file
- **WHEN** the agent passes a `file://` address
- **THEN** the tool SHALL refuse at once and no approval SHALL be shown
