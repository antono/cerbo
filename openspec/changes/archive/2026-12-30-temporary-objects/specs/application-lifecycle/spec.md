# Spec Delta

## ADDED Requirements

### Requirement: Quit lists unsaved temporary objects

When there are temporary objects that were not saved, the quit confirmation dialog SHALL list them by title and type, say that they will be deleted, and show a "Save to Vault" button beside each one. Saving one SHALL keep the dialog open and mark that row as saved. Objects of a vault other than the open one SHALL be listed with their vault's name. With no temporary objects the dialog SHALL be as before. Confirming SHALL delete the ones not saved; a saved one SHALL be part of the exit commit.

#### Scenario: Two unsaved objects
- **WHEN** the person presses `Ctrl+Q` with the temporary note "Q4 report" and the temporary database "Costs"
- **THEN** the dialog SHALL list both, each with its own "Save to Vault" button, and say that they will be deleted

#### Scenario: Save one and quit
- **WHEN** the person clicks "Save to Vault" beside "Q4 report" and then "Quit"
- **THEN** "Q4 report" SHALL be an object of the vault and "Costs" SHALL be deleted

#### Scenario: Saved row
- **WHEN** the person clicks "Save to Vault" beside "Q4 report"
- **THEN** the dialog SHALL stay open, the row SHALL read as saved and its button SHALL be gone

#### Scenario: Cancel keeps them
- **WHEN** the person chooses "Cancel"
- **THEN** the app SHALL keep running and the unsaved temporary objects SHALL stay

#### Scenario: Nothing temporary
- **WHEN** the person presses `Ctrl+Q` with no temporary object
- **THEN** the dialog SHALL show no list

#### Scenario: Keyboard
- **WHEN** the dialog lists temporary objects
- **THEN** `Tab` SHALL reach each "Save to Vault" button, "Cancel" and "Quit", and `Esc` SHALL dismiss the dialog

#### Scenario: A long list on a phone-sized window
- **WHEN** the dialog lists more objects than fit the window
- **THEN** the list SHALL scroll and "Cancel" and "Quit" SHALL stay reachable
