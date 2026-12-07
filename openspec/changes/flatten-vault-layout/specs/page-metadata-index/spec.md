# Spec Delta

## MODIFIED Requirements

### Requirement: Remove legacy backrefs files

A full `cerbo index` of a vault SHALL delete every `backrefs.ttl` file of live objects in that vault and report how many it deleted. Cerbo SHALL ignore `backrefs.ttl` files everywhere else, and SHALL NOT read backlinks from them.

#### Scenario: Upgrading an existing vault
- **WHEN** a vault still contains 137 `backrefs.ttl` files and the user runs `cerbo index`
- **THEN** no `backrefs.ttl` SHALL remain under `vault/`
- **THEN** the summary SHALL report 137 removed legacy files

#### Scenario: Leftover file is ignored
- **WHEN** an object still has a `backrefs.ttl` that names a page which no longer links to it
- **THEN** that page SHALL NOT be listed as a backlink
