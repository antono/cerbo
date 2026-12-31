# canvas-editor Specification

## Purpose

The desktop app's viewer and editor for canvas objects: showing a board of
cards and edges and changing it by hand, on a desktop window and on a phone.

## Requirements

### Requirement: Opening a canvas
Opening a canvas SHALL show its board in the canvas viewer: every card at its position and size, in z-order, groups behind the cards inside them, every edge with its label, colours as stored, and the whole board fitted into view.

#### Scenario: Open a board
- **WHEN** the person opens a canvas with three cards and two edges
- **THEN** the viewer shows the three cards and the two edges, all in view

### Requirement: Card content
A text card SHALL show its Markdown rendered like a note's preview. An object card SHALL show the object's title and, for a note, the start of its text; a click on its title SHALL open that object. A link card SHALL show its URL. A card naming a missing object SHALL say so.

#### Scenario: Open an object from its card
- **WHEN** the person clicks the title on the card of note "Dashin"
- **THEN** the note "Dashin" opens

#### Scenario: Missing object
- **WHEN** a card names an object that is not in the vault
- **THEN** the card says the object is missing and the canvas still opens

### Requirement: Moving around the board
The person SHALL pan by dragging empty board or with the scroll wheel, zoom with Ctrl+wheel, a pinch, or the zoom buttons, and fit the board into view with a button.

#### Scenario: Fit view
- **WHEN** the person has zoomed into one card and presses Fit view
- **THEN** every card is in view again

### Requirement: Adding cards
The toolbar SHALL add a text card, an object card (chosen with the object picker) and a link card (asking for a URL), placed in the middle of the visible board.

#### Scenario: Add an object card
- **WHEN** the person chooses Add object and picks the note "Ann"
- **THEN** a card for "Ann" appears in the middle of the view and is saved as `cerbo:///<uuid of Ann>`

### Requirement: Changing cards
The person SHALL move a card by dragging it, resize it by its handles, edit a text card's Markdown by double-clicking it, and delete the selected cards and edges with Delete or the toolbar. Deleting a card SHALL delete its edges. Moving a group SHALL move the cards inside it.

#### Scenario: Delete a card
- **WHEN** the person selects a card with two edges and presses Delete
- **THEN** the card and both edges are gone from the saved canvas

### Requirement: Edges
The person SHALL draw an edge by dragging from a card's side handle to another card, and edit an edge's label by double-clicking it. A label that is a known CURIE SHALL be shown as a typed link.

#### Scenario: Connect two cards
- **WHEN** the person drags from the right handle of card A onto card B
- **THEN** an edge from A to B exists and is saved, with `fromSide` and `toSide` set

### Requirement: Groups and colours are kept
The editor SHALL draw groups and colours but SHALL NOT offer to create a group or change a colour; every group, colour and unknown field SHALL survive editing.

#### Scenario: Edit next to a group
- **WHEN** the person moves a card on a canvas imported with a red group
- **THEN** the saved canvas still has the group with its colour

### Requirement: Saving
Every change SHALL be saved without a Save button, shortly after the last change. A save SHALL be refused when `canvas.json` changed since the editor read it; the editor SHALL then reload the canvas and tell the person. A change made outside the app SHALL be shown when no edit is pending.

#### Scenario: Changed by an agent
- **WHEN** an agent edits the open canvas while the person is not editing
- **THEN** the board shows the agent's change

### Requirement: Canvas on a phone
On a phone-sized window the board SHALL fill the screen, pan and zoom by touch, keep its toolbar on screen, and open card text editing and pickers in dialogs whose buttons stay reachable.

#### Scenario: Add a text card on a phone
- **WHEN** the person on a phone taps Add text and types "Idea"
- **THEN** a card "Idea" is on the board and the toolbar is still on screen

### Requirement: Pinch zooms the board, not the interface
A pinch or Ctrl+wheel anywhere in the canvas viewer SHALL zoom the board
toward the pointer and SHALL NOT zoom the app interface.

#### Scenario: Pinch over a card
- **WHEN** the person pinches the touchpad with the pointer over a card
- **THEN** the canvas board zooms and the app interface zoom does not change
