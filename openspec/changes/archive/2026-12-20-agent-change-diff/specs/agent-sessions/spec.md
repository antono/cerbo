## ADDED Requirements

### Requirement: A page change carries its texts

When an agent's write to a page or a memory is applied, the `page_changed` event of its session SHALL carry the object's `page.md` text from just before the write (`before`, empty for a new object) and just after it (`after`). The texts SHALL be left out when the object is of another kind (view, database, ontology, attachment), when it was moved to the trash, or when either text is larger than 256 KiB. A feed whose `page_changed` events carry no texts SHALL still be read.

#### Scenario: An edit carries before and after
- **WHEN** an agent edits a page whose text is "a b c" to "a x c"
- **THEN** the `page_changed` event SHALL carry `before` "a b c" and `after` "a x c"

#### Scenario: A new page starts empty
- **WHEN** an agent creates a page with the text "hello"
- **THEN** the `page_changed` event SHALL carry `before` "" and `after` "hello"

#### Scenario: A database edit carries no texts
- **WHEN** an agent adds a row to a database
- **THEN** its `page_changed` event SHALL carry neither `before` nor `after`
