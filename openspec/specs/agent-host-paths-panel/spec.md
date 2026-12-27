# agent-host-paths-panel Specification

## Purpose

TBD - created by archiving change host-paths-list. Update Purpose after archive.

## Requirements

### Requirement: Allowed paths are a list with a mode switch

While host access is on, the agent panel SHALL show each allowed path as a row
with the path, a Write switch whose state is the path's mode, the mode in
words, and a trash button. Turning Write on SHALL ask for confirmation before
the path is raised; turning it off SHALL lower the path at once. The trash
SHALL remove the path.

#### Scenario: Raising a path to write

- **WHEN** the person turns Write on for a read-only path and confirms
- **THEN** the path is stored with write, and its row says "Read and write"

#### Scenario: Cancelling the raise

- **WHEN** the person turns Write on and cancels the confirmation
- **THEN** the path stays read only and the switch is off

#### Scenario: Lowering a path

- **WHEN** the person turns Write off
- **THEN** the path is read only at once, without a question

#### Scenario: Removing a path

- **WHEN** the person taps the trash of a path
- **THEN** the path is no longer allowed and its row is gone

#### Scenario: On a phone

- **WHEN** the list is shown on a phone-sized window
- **THEN** every row's switch and trash are on screen and the path is cut with an ellipsis, not wrapped over them
