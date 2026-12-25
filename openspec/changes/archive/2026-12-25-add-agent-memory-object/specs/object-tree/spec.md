# Spec Delta

## MODIFIED Requirements

### Requirement: Type filter
The tree SHALL have a filter of object types offering each type present in the vault. The filter SHALL be kept per vault on this device and SHALL NOT be written into the vault. By default every type SHALL be shown except attachments and agent memories.

#### Scenario: Attachments and agent memories hidden by default
- **WHEN** a vault is opened for the first time on this device
- **THEN** the tree shows pages, ontologies databases and canvases, and no attachments or agent memories

#### Scenario: Show attachments
- **WHEN** the person turns attachments on in the filter and reopens the vault
- **THEN** attachments are shown
