## ADDED Requirements

### Requirement: Canvas by touch

`cerbruno` SHALL take fingers on a canvas as `canvas-editor` asks in "Canvas on a phone", although other parts about phones do not bind it. One finger SHALL move the board, or in Write mode the card it lands on. Two fingers SHALL zoom the board toward their middle and move it with them, and SHALL NOT move a card or change what is selected.

#### Scenario: Move the board with a finger
- **WHEN** the person drags one finger over empty board
- **THEN** the board SHALL move with the finger and the canvas file SHALL NOT change

#### Scenario: Second finger during a move
- **WHEN** the person moves the board with one finger and puts a second one down
- **THEN** the board SHALL stay where it is, and spreading the fingers SHALL zoom it

#### Scenario: Pinch that begins on a card
- **WHEN** the person in Write mode puts two fingers on a card and spreads them
- **THEN** the board SHALL zoom, and the card SHALL neither move nor be selected

### Requirement: Canvas handles for a finger

The side handles and corners of a selected card SHALL be caught by a finger that lands near them, farther away than a mouse may be. The middle of a card SHALL always move the card, however small it is drawn.

#### Scenario: Connect two cards with a finger
- **WHEN** a card is selected and the person drags a finger from beside its right handle onto another card
- **THEN** the canvas file SHALL have an edge between the two cards

### Requirement: Canvas in a phone-sized window

In a narrow window every tool of the canvas SHALL be on screen and the board SHALL fill the rest of the page. The buttons of its dialogs SHALL stay on screen in a low window.

#### Scenario: Add a text card in a phone-sized window
- **WHEN** the person taps Add text in a window of 360 by 640 points, types "Idea" and taps Add
- **THEN** the card SHALL be on the board and every tool SHALL still be on screen

#### Scenario: Low window
- **WHEN** a dialog of the canvas is open and the window is only 300 points high
- **THEN** its buttons SHALL be on screen
