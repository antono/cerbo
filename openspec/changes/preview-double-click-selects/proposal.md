# A double click selects a word

## Why

A double click on a page that is read switches it to writing. People double
click to select a word, for example to copy it, and land in the editor.

## What Changes

- In the native desktop a double click on a page in view mode selects the word
  under the pointer and stays in view mode, as in other programs.
- `i`, `Ctrl+E` and the mode button switch to writing, as before.
- A double click that edits one thing stays: a text card or an edge label of a
  canvas in edit mode, a cell of a database.

The web desktop still starts writing on a double click; it is not part of this
change.

## Capabilities

### Modified Capabilities

- `object-view-modes`: what a double click does in view mode.

## Impact

`desktop/markdown` (the event of a double click is gone), `desktop/preview`,
`desktop/agent`, and their tests.
