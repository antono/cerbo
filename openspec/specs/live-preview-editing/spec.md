# live-preview-editing Specification

## Purpose

Defines how the page editor's Write mode shows markdown: the user edits the
markdown text itself, but away from the caret it reads like the rendered page,
with syntax marks hidden and links, images and task boxes shown in place.

## Requirements

### Requirement: Markdown is the edited text
The Write mode SHALL edit the page's markdown as plain text. Hiding or styling
syntax SHALL change only what is displayed: the saved `page.md` SHALL contain
exactly the characters the user typed, pasted or inserted through a picker,
with no reformatting.

#### Scenario: Open and save without edits
- **WHEN** the user opens a page in Write mode, moves the caret through it and leaves without typing
- **THEN** the page is not saved and its `page.md` bytes are unchanged

#### Scenario: Edit one word
- **WHEN** the user changes one word in a paragraph next to a table and a code block
- **THEN** the saved `page.md` differs from the previous one only in that word

### Requirement: Syntax hidden away from the caret
Outside the element under the caret or selection, the Write mode SHALL hide
markdown syntax marks and style the text as it reads. This covers heading
hashes, emphasis and strike marks, inline code backticks, link brackets and
URLs, list and quote marks, and the fences of code blocks. A hidden mark SHALL
reappear as soon as the caret or selection enters its element.

#### Scenario: Heading away from the caret
- **WHEN** the caret is on another line than `## Section 137`
- **THEN** the line shows `Section 137` in the second-level heading style without `## `

#### Scenario: Caret enters emphasis
- **WHEN** the caret moves into the word `bold` of `**bold**`
- **THEN** both `**` marks are shown and can be edited

#### Scenario: Selection across elements
- **WHEN** the user selects text spanning a link and the next paragraph
- **THEN** the link's full markdown is shown for the duration of the selection

### Requirement: Caret moves over hidden marks
Moving the caret with arrow keys, Home/End or a click SHALL treat a hidden
mark as not there: one arrow press SHALL NOT be spent on an invisible
character, and a click on styled text SHALL put the caret at the clicked
character of the visible text.

#### Scenario: Arrow past a hidden link URL
- **WHEN** the caret is right before a link shown as its title and the user presses the right arrow repeatedly
- **THEN** the link's markdown is revealed and the caret walks through it character by character

#### Scenario: Click into styled heading
- **WHEN** the user clicks the fourth character of a heading shown without its `#` marks
- **THEN** the caret lands after that character in the markdown

### Requirement: Cerbo links shown by their target
A `[Text](cerbo:///<uuid>)` link, a `cerbo://objects/<uuid>` link and a
`[[Title]]` wikilink SHALL be shown away from the caret as their text, styled
as resolved when the target object exists and as broken when it does not.
Ctrl/Cmd-click on a resolved link SHALL open its target.

#### Scenario: Resolved link
- **WHEN** a paragraph contains `[Berlin](cerbo:///<uuid>)` and the object exists, and the caret is elsewhere
- **THEN** the editor shows `Berlin` in the resolved-link style

#### Scenario: Broken link
- **WHEN** the link's UUID matches no object
- **THEN** the editor shows the text in the broken-link style

#### Scenario: Open a link from the editor
- **WHEN** the user Ctrl/Cmd-clicks a resolved link
- **THEN** the target object opens and the edited page is saved first if it has changes

### Requirement: Images shown inline
An image whose source is an attachment of the vault or an `https` URL SHALL
be shown below its markdown line when the caret is not on that line. An
attachment that is not downloaded SHALL show the same placeholder as the
preview.

#### Scenario: Attachment image
- **WHEN** a line holds `![plan](cerbo://objects/<uuid>)` for a downloaded image attachment and the caret is elsewhere
- **THEN** the image is shown in place of the line's markdown

#### Scenario: Image under the caret
- **WHEN** the caret moves onto that line
- **THEN** the markdown is shown and the image stays visible below it

### Requirement: Task boxes toggle from the editor
A task list item SHALL show a checkbox in place of `[ ]` or `[x]` when the
caret is not on it. Clicking the checkbox SHALL flip that item's mark in the
markdown and SHALL NOT move the caret.

#### Scenario: Tick a task
- **WHEN** the user clicks the checkbox of `- [ ] open task 137`
- **THEN** the line becomes `- [x] open task 137` and the page is saved by autosave

### Requirement: Code blocks highlighted in place
A fenced code block SHALL be shown with syntax colours for its language in
the Write mode, whatever the page size. Highlighting SHALL be limited to the
visible part of the page and the text around it, so that it does not slow down
typing or opening the page.

#### Scenario: Code block on a large page
- **WHEN** the user scrolls to a `ts` code block near the end of the 137 KB fixture page
- **THEN** the block shows TypeScript colours within one second of coming into view

### Requirement: Tables readable while editing
A GFM table SHALL be shown with its columns aligned and its pipes and
delimiter row hidden, when the caret is outside the table. With the caret
inside, the table's markdown SHALL be shown.

#### Scenario: Table away from the caret
- **WHEN** the caret is outside a two-column table
- **THEN** the table is shown as a grid without `|` and `---` marks

### Requirement: Same editor for every page size
The Write mode SHALL use the same editor, with the same syntax display, for
small and large pages. A page SHALL NOT switch to a plainer input because of
its size.

#### Scenario: Large page keeps its styling
- **WHEN** the user opens the 137 KB fixture page in Write mode
- **THEN** headings, links and code blocks are styled as on a small page

### Requirement: Live preview on the phone
The Write mode SHALL behave the same on a phone-sized window: hidden syntax,
revealed syntax under the caret, the on-screen keyboard's text input,
autocorrect and composition SHALL work, and the caret SHALL stay above the
keyboard.

#### Scenario: Type with an on-screen keyboard
- **WHEN** the user types a word with composition (autocomplete suggestion accepted) on a phone
- **THEN** the word is inserted once at the caret and the page markdown contains it once
