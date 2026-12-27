# navigation-history Specification

## Purpose

TBD - created by archiving change object-navigation-history. Update Purpose after archive.

## Requirements

### Requirement: Every object opened in the main area is a history step

The navigation history SHALL record every object opened in the main area: a
page in the editor and an object shown in a viewer (a canvas, a database, an
ontology), however it was opened (the tree, a link, search, a card, New).
Opening the object that is already the current step SHALL NOT add a step.
Opening an object after going back SHALL drop the steps ahead. A view (shown
in the sidebar) and an attachment (opened in another application) SHALL NOT
be recorded.

#### Scenario: A canvas is a step

- **WHEN** the person opens page "Ann" and then canvas "Board"
- **THEN** Back is offered
- **AND** Back opens "Ann"
- **AND** Forward then opens "Board" in its viewer

#### Scenario: A page after a canvas

- **WHEN** the person opens page "Ann", canvas "Board", then page "Dashin" and goes Back
- **THEN** "Board" opens in its viewer

#### Scenario: A view is not a step

- **WHEN** the person switches the sidebar to a view
- **THEN** the history does not change

### Requirement: Back and Forward reopen a step as its kind opens

Back and Forward SHALL open the step's object as it opens from the tree: a
page in the editor, any other object in its viewer, without adding a step.
A step whose object is no longer in the open vault SHALL be skipped in the
direction of travel. Back and Forward SHALL be offered whenever a step lies
in that direction, whatever kind of object is open.

#### Scenario: A deleted object is skipped

- **WHEN** the history is "Ann", "Board", "Dashin", "Board" is deleted, and the person goes Back from "Dashin"
- **THEN** "Ann" opens

#### Scenario: Back from a viewer on a phone

- **WHEN** on a phone-sized window the person opens page "Ann", then canvas "Board"
- **THEN** the Back button is on screen and opens "Ann"
