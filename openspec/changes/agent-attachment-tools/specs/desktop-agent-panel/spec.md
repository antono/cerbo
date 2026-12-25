## ADDED Requirements

### Requirement: Paste from the system clipboard

When a paste into the composer carries no file, and its text is empty or only the path list a file manager leaves beside copied files, the composer SHALL ask the system clipboard for copied files and, without any, for a picture, and SHALL attach what it gets within the limits of a message. A picture taken this way SHALL be named `pasted-image.png`. With nothing on the clipboard the text SHALL be pasted as plain text.

#### Scenario: A picture the webview did not expose
- **WHEN** a picture is on the system clipboard and the paste event carries no file and no text
- **THEN** the composer SHALL show the chip `pasted-image.png` with a thumbnail

#### Scenario: A picture the webview exposes
- **WHEN** a picture is on the system clipboard and the person presses Ctrl+V in the composer
- **THEN** the composer SHALL show one chip for the picture

#### Scenario: Files copied in a file manager
- **WHEN** the person copied `report.pdf` in a file manager and pastes into the composer
- **THEN** the composer SHALL show the chip `report.pdf` and SHALL NOT insert the file's path as text

#### Scenario: Plain text
- **WHEN** the clipboard holds only the text `hello`
- **THEN** `hello` SHALL be inserted as plain text and no chip SHALL appear
