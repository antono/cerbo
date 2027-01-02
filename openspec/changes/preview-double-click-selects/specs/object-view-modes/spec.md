## ADDED Requirements

### Requirement: A double click does not leave view mode

In the native desktop a double click on the content of a page in view mode
SHALL select the word under the pointer and SHALL NOT switch to edit mode.

#### Scenario: Double click on a word
- **WHEN** the person double-clicks a word of a page in view mode
- **THEN** the word is selected and the page stays in view mode

#### Scenario: Start writing
- **WHEN** the person presses `i`, `Ctrl+E` or the mode button in view mode
- **THEN** the page switches to edit mode
