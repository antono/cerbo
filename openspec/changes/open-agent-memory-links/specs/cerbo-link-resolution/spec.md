# Spec Delta

## ADDED Requirements

### Requirement: Links to an agent memory open the memory

A `cerbo:///<uuid>` or `cerbo://<current-vault>/<uuid>` link naming a Memory SHALL be treated as a resolved link and, on click in the preview or Ctrl/Cmd-click in the editor, SHALL open that memory in the page editor. A `[[Title]]` wikilink whose title names a Memory SHALL resolve and navigate to that memory in the same way.

#### Scenario: Preview link to a memory
- **WHEN** a page contains `[Trip rule](cerbo:///<uuid of a Memory>)` and the user clicks it in the preview
- **THEN** the memory opens in the page editor and no "Nothing in this vault has the id" error is shown

#### Scenario: Write-mode link to a memory
- **WHEN** a page contains `[Trip rule](cerbo:///<uuid of a Memory>)` or `[[Trip rule]]` in Write mode
- **THEN** the link is styled as resolved and Ctrl/Cmd-click opens the memory in the page editor

#### Scenario: Wikilink to a memory in the preview
- **WHEN** a page contains `[[Trip rule]]` and "Trip rule" is a Memory in the vault
- **THEN** the wikilink is resolved and clicking it opens the memory in the page editor

#### Scenario: Missing UUID still reports an error
- **WHEN** a `cerbo:///<uuid>` link names no object of the vault
- **THEN** the link stays unresolved and clicking it reports that nothing in the vault has that id
