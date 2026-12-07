# Spec Delta

## MODIFIED Requirements

### Requirement: Vault files use the empty authority for their own vault
Files inside a vault (`page.md`, `meta.ttl`, `annotations.ttl`, the prefix map) SHALL name objects of the same vault as `cerbo:///<object>` and SHALL NOT contain the vault's own UUID in a `cerbo:` URI. Reading SHALL resolve an empty authority to the vault being read.

#### Scenario: Link in a page
- **WHEN** a page of vault `V` contains `[B](cerbo:///B)`
- **THEN** the graph SHALL contain `<cerbo://V/A> schema:citation <cerbo://V/B>`

#### Scenario: Writing normalises own-vault IRIs
- **WHEN** a page of vault `V` is saved with `[B](cerbo://V/B)`
- **THEN** the stored `page.md` SHALL contain `[B](cerbo:///B)`

#### Scenario: Another vault's IRI is kept
- **WHEN** a page of vault `V` is saved with `[X](cerbo://W/X)` and `W` ≠ `V`
- **THEN** the stored `page.md` SHALL contain `cerbo://W/X` unchanged

#### Scenario: Copied vault stays consistent
- **WHEN** the files of vault `V` are copied into a new vault `W` (with a new `cerbo.toml` id)
- **THEN** every link in `W` SHALL resolve to objects of `W`
