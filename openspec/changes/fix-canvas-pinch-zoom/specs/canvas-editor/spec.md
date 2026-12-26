# Spec Delta

## Purpose

The desktop app's viewer and editor for canvas objects: showing a board of
cards and edges and changing it by hand, on a desktop window and on a phone.

## ADDED Requirements

### Requirement: Pinch zooms the board, not the interface
A pinch or Ctrl+wheel anywhere in the canvas viewer SHALL zoom the board
toward the pointer and SHALL NOT zoom the app interface.

#### Scenario: Pinch over a card
- **WHEN** the person pinches the touchpad with the pointer over a card
- **THEN** the canvas board zooms and the app interface zoom does not change
