## MODIFIED Requirements

### Requirement: List page attachments
The system SHALL list the attachments a page uses by reading the `cerbo:///<uuid>` links in the page's `page.md` and keeping those whose target is an existing Attachment object, each once, in order of first appearance. No other file records which attachments a page uses.

#### Scenario: Request attachment list for page
- **WHEN** a page links to the attachment A twice and then to the attachment B
- **THEN** the list is A, B

#### Scenario: Links to pages are not attachments
- **WHEN** a page links to another page and to an attachment
- **THEN** the list holds only the attachment

#### Scenario: A link to a deleted attachment is skipped
- **WHEN** a page links to an attachment that no longer exists
- **THEN** the list does not include it

### Requirement: Render attachment in page
The system SHALL support `![Alt Text](cerbo:///<uuid>)` markdown syntax for embedding attachments in pages.

#### Scenario: Embed image attachment
- **WHEN** `page.md` contains `![Screenshot](cerbo:///<uuid>)`
- **THEN** the editor/preview SHALL resolve the UUID to the attachment's file path
- **THEN** the image SHALL be rendered in the preview

#### Scenario: Link to non-image attachment
- **WHEN** `page.md` contains `[Download PDF](cerbo:///<uuid>)`
- **THEN** the editor/preview SHALL resolve to the PDF file path
- **THEN** a download link SHALL be rendered
