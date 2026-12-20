## MODIFIED Requirements

### Requirement: Changed pages are visible

When the agent changes a page, the feed SHALL link to it, once per page and turn, and opening it SHALL show the new content. If the page is open and clean it SHALL refresh by itself.

When the turn's `page_changed` events for that object carry texts, clicking the link SHALL open the object in the main area as a read-only word diff from the `before` of the turn's first event to the `after` of its last: removed text struck through in red, added text in green, unchanged text as is. A bar over the diff SHALL name it as the agent's changes and offer "Close diff", which SHALL show the object in its editor again. Opening any object SHALL close the diff. When the events carry no texts, clicking the link SHALL open the object as before.

#### Scenario: Open the changed page
- **WHEN** the user clicks the page link in an applied-change row whose events carry no texts
- **THEN** the page SHALL open with the agent's edit

#### Scenario: See what the agent changed
- **WHEN** the agent changed "a b c" to "a x c" in a turn and the user clicks its row
- **THEN** the main area SHALL show "b" struck through in red and "x" in green between "a" and "c"

#### Scenario: Two writes in one turn show as one diff
- **WHEN** the agent changed "a" to "b" and then "b" to "c" in one turn
- **THEN** the row's diff SHALL show "a" removed and "c" added, and no "b"

#### Scenario: Close the diff
- **WHEN** the user clicks "Close diff"
- **THEN** the object SHALL show in its editor with its current text

#### Scenario: The diff on a phone
- **WHEN** the user opens a row's diff on a phone-sized window
- **THEN** "Close diff" SHALL be on screen and the diff SHALL scroll to its end
