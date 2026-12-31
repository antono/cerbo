# touchpad-pinch Specification

## Purpose

What a pinch on the touchpad does: it zooms the canvas under the pointer and
never the app's interface.

## Requirements

### Requirement: A touchpad pinch never zooms the interface

A pinch on the touchpad SHALL NOT change the scale of the app's interface.

#### Scenario: Pinch over a page

- **WHEN** the person pinches on the touchpad over a note, a panel or the sidebar
- **THEN** the interface keeps its scale

### Requirement: A touchpad pinch zooms the canvas under the pointer

A pinch on the touchpad over a canvas SHALL zoom its board toward the pointer.

#### Scenario: Pinch over a canvas

- **WHEN** the person spreads two fingers on the touchpad over a canvas
- **THEN** the board grows around the pointer and the interface keeps its scale
