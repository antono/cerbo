# object-view-modes Specification

## Purpose

Object viewers that can change their object have a view mode and an edit mode,
with view mode as the default and the same toggle a note uses.

## Requirements

### Requirement: View mode by default

An object that has an edit mode SHALL open in view mode unless the app has
switched to edit mode. A canvas SHALL open in view mode: its board pans and
zooms, links and object cards open, and cards cannot be moved, resized,
connected, edited, added or deleted. The edit/preview action (`Ctrl+E`) and the
floating mode button SHALL switch the canvas between view and edit mode.

#### Scenario: Open a canvas
- **WHEN** the person opens an existing canvas
- **THEN** the canvas is in view mode and the edit-only card controls are not shown

#### Scenario: Enter edit mode
- **WHEN** the person presses `Ctrl+E` or the floating mode button while viewing a canvas
- **THEN** the canvas enters edit mode and its card editing toolbar appears

#### Scenario: Leave edit mode
- **WHEN** the person toggles back to view mode
- **THEN** the board is read-only again while its cards are still visible

### Requirement: Canvas zoom controls work

The canvas toolbar's Zoom in, Zoom out and Fit view buttons SHALL change the
board viewport.

#### Scenario: Zoom in with the button
- **WHEN** the person presses the canvas Zoom in button
- **THEN** the board zoom increases around the centre of the view
