# Spec Delta

## ADDED Requirements

### Requirement: The hidden sidebar comes back at the left edge

While the left sidebar is hidden, moving the pointer to the left edge of the
app window SHALL reveal it. The revealed sidebar SHALL slide in quickly over
the page and SHALL cover the full height of the content area below the
window toolbar, without changing the page's layout or width. Moving the
pointer away SHALL hide it again unless it was pinned open. The behavior
SHALL NOT apply on a touch screen, where no pointer rests at an edge.

#### Scenario: Pointer at the left edge

- **WHEN** the sidebar is hidden and the pointer reaches the left edge of the window
- **THEN** the sidebar slides in over the page, quickly and without a fade
- **AND** it covers the content area's full height, below the window toolbar, with no gap that shows the page under it
- **AND** the page keeps its width and position

#### Scenario: Pointer leaves

- **WHEN** the revealed sidebar was not pinned and the pointer leaves it
- **THEN** the sidebar hides again

#### Scenario: Pinned open

- **WHEN** the person pinned the sidebar open before hiding the pointer
- **THEN** the sidebar stays after the pointer leaves

#### Scenario: Phone

- **WHEN** the app runs on a touch screen
- **THEN** no edge reveal is triggered by a pointer
