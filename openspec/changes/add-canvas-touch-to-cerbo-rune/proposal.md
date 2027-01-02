# Proposal

## Why

The canvas of `cerbo-rune` has every feature of `cerbo-desktop` but one: `canvas-editor` asks for a canvas that works on a phone-sized window and by touch. `port-desktop-features-to-cerbruno` left phones out. Linux phones, tablets and laptops with a touchscreen need it.

## What Changes

- A finger moves the board, and in Write mode cards; two fingers zoom and move the board together.
- A second finger that lands during a one-finger move goes on from where the board is, instead of putting it back.
- A pinch that begins on a card neither moves the card nor changes what is selected.
- Side handles and corners can be caught with a finger, whose tip is larger than a pointer.
- In a narrow window the tools of the canvas are as large as in `cerbo-desktop` and all fit in the smallest window.
- The dialogs of the canvas keep their buttons within reach in a low window.

### Non-goals

- A build for Android or another system. `cerbo-rune` stays a Linux program.
- Phone layouts and touch for the other parts of the app.
- Selecting several cards by touch; `cerbo-desktop` has no way for it either.
- Changes to `cerbo-desktop`, `core` or the canvas file.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `native-desktop-ui`: a requirement for the canvas by touch and in a phone-sized window. `canvas-editor` does not change.

## Impact

- `cerbruno/crates/data/src/canvas` and its tests.
- `cerbruno/crates/testkit`: fingers for tests.
