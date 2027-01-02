# Make cerbo-rune touch friendly

## Why

`cerbo-rune` is to run on phones later: on Android and on mobile Linux. Fingers work on the canvas only (change `add-canvas-touch-to-cerbo-rune`). Elsewhere rows are 20 to 28 points high, some actions appear only under a mouse pointer, some need a key, and nothing leaves room for an on-screen keyboard.

## What Changes

- After the first touch everything that is pressed gets at least 40 by 40 points. With a mouse it goes back to the dense look.
- What shows under the pointer only is there for a finger too: shown at once, or in the menu a long press opens.
- What only a key does gets something to tap while fingers are used.
- A swipe from the left edge opens the page tree.
- The window leaves room for the on-screen keyboard and for the bars and the camera of a phone.
- Every view and dialog fits a window of 360 by 640 points.
- The tests look for targets that are too small in every view and dialog, so that new ones are found too.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `native-desktop-ui`: touch in the whole app, not only on the canvas.

## Impact

- `cerbruno/crates/*`: sizes, menus and layout; no data format and no other client changes.
- No Android package and no package for mobile Linux yet. Each gets a change of its own, which this one prepares.
