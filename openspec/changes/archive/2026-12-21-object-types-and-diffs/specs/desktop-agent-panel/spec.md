## MODIFIED Requirements

### Requirement: Changed pages are visible

When the agent changes an object, the feed SHALL link to it, once per object and turn, and opening it SHALL show the new content. If the object is open and clean it SHALL refresh by itself.

When the turn's `page_changed` events for that object carry files, clicking the link SHALL open the object in the main area as a read-only word diff, per file, from the `before` of the turn's first event that carried the file to the `after` of its last: removed text struck through in red, added text in green, unchanged text as is, with a heading per file when there are several. A bar over the diff SHALL name it as the agent's changes and offer "Close diff", which SHALL show the object in its editor or viewer again. Opening any object SHALL close the diff. When the events carry no files, clicking the link SHALL open the object as before.

#### Scenario: Open the changed page
- **WHEN** the user clicks the page link in an applied-change row whose events carry no files
- **THEN** the page SHALL open with the agent's edit

#### Scenario: See what the agent changed
- **WHEN** the agent changed "a b c" to "a x c" in a turn and the user clicks its row
- **THEN** the main area SHALL show "b" struck through in red and "x" in green between "a" and "c"

#### Scenario: Two writes in one turn show as one diff
- **WHEN** the agent changed "a" to "b" and then "b" to "c" in one turn
- **THEN** the row's diff SHALL show "a" removed and "c" added, and no "b"

#### Scenario: See what the agent changed in a database
- **WHEN** the agent added the row "ship" to the table "Tasks" in a turn and the user clicks its row
- **THEN** the main area SHALL show a "Tasks" section with "ship" in green

#### Scenario: Close the diff
- **WHEN** the user clicks "Close diff"
- **THEN** the object SHALL show in its editor or viewer again

#### Scenario: The diff on a phone
- **WHEN** the user opens a row's diff on a phone-sized window
- **THEN** "Close diff" SHALL be on screen and the diff SHALL scroll to its end
