## ADDED Requirements

### Requirement: The agent knows what is open

A message MAY carry what is open in the sending window: the main-area object and the sidebar view, each by UUID, title and type. The agent SHALL receive a note naming them as `[title](cerbo:///<uuid>)` links before the text on the first message of a live session and whenever it differs from what the session was last told, and no note otherwise. The note SHALL NOT be part of the message event.

#### Scenario: First message
- **WHEN** the page "Vendor onboarding" is open in the view "Work" and the person sends the first message of a session
- **THEN** the agent SHALL receive a note with `[Vendor onboarding](cerbo:///<uuid>)` and `[Work](cerbo:///<uuid>)` before the text

#### Scenario: Nothing changed
- **WHEN** the person sends a second message with the same page and view open
- **THEN** the agent SHALL receive no note

#### Scenario: Page changed
- **WHEN** the person opens the page "Index" and sends another message
- **THEN** the agent SHALL receive a note naming "Index"

#### Scenario: Nothing open
- **WHEN** no object is open and the person sends the first message
- **THEN** the note SHALL say that no object is open

#### Scenario: Hidden from the feed
- **WHEN** a message was sent with a note
- **THEN** the feed SHALL show only the person's text
