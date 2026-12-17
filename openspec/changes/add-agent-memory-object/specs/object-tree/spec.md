# Spec Delta

## MODIFIED Requirements

### Requirement: Type filter
The tree SHALL have a filter of object types offering each type present in the vault. The filter SHALL be kept per vault on this device and SHALL NOT be written into the vault. By default every type SHALL be shown except attachments and memories.

#### Scenario: Attachments hidden by default
- **WHEN** a vault is opened for the first time on this device
- **THEN** the tree shows pages, ontologies and databases, and no attachments

#### Scenario: Show attachments
- **WHEN** the person turns attachments on in the filter and reopens the vault
- **THEN** attachments are shown

#### Scenario: Memories hidden by default
- **WHEN** a vault with memories is opened for the first time on this device
- **THEN** the tree shows no memory, and the filter offers memories

#### Scenario: Show memories
- **WHEN** the person turns memories on in the filter
- **THEN** each memory is shown at its virtual path with the memory icon, and opens in the page editor
