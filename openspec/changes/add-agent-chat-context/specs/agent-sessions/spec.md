# Spec Delta

## ADDED Requirements

### Requirement: Context of a message

A context entry SHALL name an object by its UUID and title and MAY carry a quote. An entry without a quote SHALL be given to the agent as the object: embedded where the agent takes embedded context and the object can be read as text, else as a link to its `cerbo://<vault>/<uuid>` IRI. An entry with a quote SHALL be given as a text block holding the quote and its source: the object's title and IRI, or "the agent chat" when it names no object. An entry with neither a valid UUID nor a quote SHALL be left out. Old events without quotes SHALL still be read.

#### Scenario: Quote from a page
- **WHEN** a message carries the quote "net 30 days" from the page "Vendor onboarding"
- **THEN** the agent SHALL receive a text block with the quote, the title "Vendor onboarding" and the page's IRI, and not the whole page

#### Scenario: Quote from the chat
- **WHEN** a message carries a quote with no object
- **THEN** the agent SHALL receive the quote marked as coming from the agent chat
