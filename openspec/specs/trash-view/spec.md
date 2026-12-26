# trash-view Specification

## Purpose

Define the trash view of the desktop app: a toolbar indicator with the number of deleted objects, and a main-area list of them where a person restores an object or empties the trash.

## Requirements

### Requirement: The toolbar shows the trash and its count

The window toolbar SHALL show a Trash button next to the git indicator in every vault, git-backed or not. When the trash holds objects the button SHALL show their number; with an empty trash it SHALL show no number. The number SHALL follow the vault: after a delete, a restore, an emptying, a discard that trashes an object, or a sync that changes the trash, it SHALL be right without reopening anything. Its tooltip SHALL say the count in words ("Trash: 3 objects", "Trash is empty").

#### Scenario: Count after a delete
- **WHEN** the trash is empty and the user deletes a note
- **THEN** the Trash button SHALL show 1

#### Scenario: Empty trash shows no number
- **WHEN** the trash holds nothing
- **THEN** the Trash button SHALL show its icon and no number

#### Scenario: On a phone
- **WHEN** the window is phone-sized
- **THEN** the Trash button and its number SHALL be on screen

### Requirement: The trash view lists deleted objects

A click on the Trash button SHALL show the trash in the main area in place of the object's editor or viewer; a second click, the view's Close button or opening any object SHALL bring the editor or viewer back, and opening the vault history SHALL replace it. The view SHALL list every object in the trash, newest deletion first: its type, its title and when it was deleted. An empty trash SHALL say so. A long list SHALL scroll.

#### Scenario: Deleted objects are listed
- **WHEN** the user deletes the note "Plan" and then the database "Tasks", and opens the trash
- **THEN** the view SHALL list "Tasks" above "Plan", each with its type and deletion time

#### Scenario: Empty
- **WHEN** the trash holds nothing and the user opens it
- **THEN** the view SHALL say the trash is empty and offer no Empty trash

#### Scenario: Scroll on a phone
- **WHEN** the trash holds more objects than fit a phone-sized window
- **THEN** the list SHALL scroll to its end

### Requirement: Restore puts an object back

Each listed object SHALL offer **Restore**, which SHALL put the object back into the vault where it was — its title, its folder and all its files — remove it from the list, lower the count and show it in the tree again. No confirmation SHALL be asked. When the same object lies in the trash more than once, only its newest copy SHALL offer Restore. A refusal (an object with the same id is live again) SHALL be said in the view and change nothing.

#### Scenario: Restore a note
- **WHEN** the user clicks Restore on the trashed note "Plan"
- **THEN** "Plan" SHALL be in the tree again with its text, SHALL leave the list, and the count SHALL go down by one

#### Scenario: Restore on a phone
- **WHEN** the trash view is open on a phone-sized window
- **THEN** each row's Restore SHALL be on screen or reachable by scrolling

### Requirement: Empty trash removes everything for good

With objects in the trash the view SHALL offer **Empty trash**. It SHALL first ask for confirmation in a dialog that says how many objects will be removed and that this cannot be undone from Cerbo; in a git-backed vault it SHALL add that committed versions stay in the vault's history. Cancel SHALL change nothing. On yes every object in the trash SHALL be removed, the view SHALL say the trash is empty and the button SHALL show no number. A failure SHALL be said in the view.

#### Scenario: Empty the trash
- **WHEN** the trash holds 3 objects and the user clicks Empty trash and confirms
- **THEN** the view SHALL say the trash is empty and the Trash button SHALL show no number

#### Scenario: Cancel
- **WHEN** the user clicks Empty trash and cancels the confirmation
- **THEN** the 3 objects SHALL still be listed

#### Scenario: The confirmation on a phone
- **WHEN** the confirmation is open on a phone-sized window, also when it is taller than the screen
- **THEN** its buttons SHALL be reachable
