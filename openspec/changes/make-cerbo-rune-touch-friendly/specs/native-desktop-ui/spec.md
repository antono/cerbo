## ADDED Requirements

### Requirement: Targets for a finger

While the person uses fingers, everything in `cerbruno` that can be pressed SHALL take a tap in an area of at least 40 by 40 points, except links inside a text and the ticks of a task list. With a mouse the sizes SHALL stay as they are. The last used of the two SHALL decide, without a restart.

#### Scenario: First tap
- **WHEN** the person touches the window for the first time
- **THEN** the rows of the page tree and the buttons of the toolbar SHALL be at least 40 points high

#### Scenario: Back to the mouse
- **WHEN** the person moves the mouse after that
- **THEN** the sizes SHALL be those for a mouse again

### Requirement: Nothing needs a pointer or a key

What `cerbruno` shows only under a mouse pointer, and what it does only on a key or with a key held, SHALL be reachable by touch too. A long press SHALL open the menu that a right click opens. Hints about keys SHALL be hidden while fingers are used.

#### Scenario: Rename from the tree
- **WHEN** the person holds a finger on a row of the page tree
- **THEN** the menu of the row SHALL open and hold all the actions the row shows under a pointer

#### Scenario: Follow a link while writing
- **WHEN** the person in Write mode taps into a link
- **THEN** a button that opens the link SHALL be offered

### Requirement: Swipe for the page tree

A swipe from the left edge of the window SHALL open the page tree where it is hidden. In a narrow window a swipe to the left over the tree SHALL close it.

#### Scenario: Open and close
- **WHEN** the person in a narrow window swipes from the left edge to the right, and then over the tree to the left
- **THEN** the tree SHALL open and close again, and the open page SHALL stay the same

### Requirement: Room for the phone

`cerbruno` SHALL keep what is pressed or typed into out of the on-screen keyboard, the bars of the system and the cutout of the screen. In a window of 360 by 640 points every view and dialog SHALL fit across, and their buttons SHALL be on screen or reached by scrolling.

#### Scenario: Keyboard over a dialog
- **WHEN** a dialog with a text field is open and the keyboard covers the lower 300 points of the window
- **THEN** the field and the buttons of the dialog SHALL be above the keyboard
