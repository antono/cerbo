# Spec Delta

## ADDED Requirements

### Requirement: Attachment takes its page's folder
An attachment added to a page SHALL get that page's virtual path, so it is listed next to the page in the tree. An attachment added with no page, or to a page at the root, SHALL have no virtual path. Moving the page later SHALL NOT move the attachment.

#### Scenario: Attachment added to a page in a folder
- **WHEN** a file is added as an attachment to a page whose virtual path is `trips/berlin`
- **THEN** the attachment's virtual path is `trips/berlin`

#### Scenario: Page moved afterwards
- **WHEN** that page is then moved to `archive`
- **THEN** the attachment's virtual path is still `trips/berlin`
