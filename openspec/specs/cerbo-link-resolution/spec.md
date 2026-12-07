# cerbo-link-resolution Specification

## Purpose

On user click, open the page a `cerbo:///<uuid>` (or `cerbo://<this vault>/<uuid>`) link names, and keep every other non-web link from navigating the app.

## Requirements

### Requirement: Cerbo URL rendering and click handling
The desktop preview SHALL render `cerbo:///<uuid>` and `cerbo://<current-vault>/<uuid>` as object links and open the target page on click. A link to another vault SHALL render as a link and, on click, show a notice that links between vaults cannot be opened yet. A click on any link that is not `http://` or `https://` SHALL NOT navigate the webview.

#### Scenario: Cerbo link renders with semantic href
- **WHEN** rendered page contains `[Page Name](cerbo:///<valid-uuid>)`
- **THEN** the link renders as `<a href="cerbo:///<uuid>">Page Name</a>`
- **AND** the href is visible/semantic (not transformed)
- **AND** the link is clickable

#### Scenario: Valid UUID resolves on click
- **WHEN** user clicks `cerbo:///<uuid>` or `cerbo://<current-vault>/<uuid>` with a valid UUID
- **THEN** the app SHALL open that page

#### Scenario: Page renamed, link still works on click
- **WHEN** a linked page is renamed and user clicks the cerbo link
- **THEN** clicking still opens the renamed page
- **AND** the link text in brackets (`[Page Name]`) may be stale, but navigation works

#### Scenario: Invalid or missing UUID
- **WHEN** user clicks a cerbo link with a non-existent UUID
- **THEN** user sees that the page was not found
- **AND** rendering is not affected and the app stays on the current page

#### Scenario: Resolve handles vault context
- **WHEN** user clicks `cerbo:///<uuid>`
- **THEN** UUID resolution is scoped to the current vault

#### Scenario: Link to another vault
- **WHEN** the user clicks `cerbo://<other-vault>/<uuid>`
- **THEN** the app SHALL show a notice and SHALL stay on the current page

#### Scenario: Unknown or old link never navigates the webview
- **WHEN** the user clicks `cerbo://<uuid>`, `cerbo://objects/<uuid>`, a relative link or any other non-http link that no handler recognises
- **THEN** the webview SHALL stay on the app page

### Requirement: Click handler attachment
Click handlers for cerbo:// links SHALL be reliably attached during page rendering and work in both desktop and web contexts.

#### Scenario: Click handler initialized
- **WHEN** page renders with cerbo:// links
- **THEN** all cerbo:// links have click handlers attached
- **AND** clicking triggers resolution and navigation
- **AND** no console errors from handler initialization

#### Scenario: Handler works in desktop app
- **WHEN** user clicks cerbo:// link in desktop app (Tauri)
- **THEN** navigation happens within the app
- **AND** resolved path is correctly interpreted for app context

#### Scenario: Handler works in web context
- **WHEN** user clicks cerbo:// link in web editor
- **THEN** navigation happens via app router (e.g., SvelteKit)
- **AND** resolved path is interpreted as relative/absolute route

### Requirement: Link text preservation
Link text in the `[...]` portion of cerbo links SHALL be preserved during rendering and MAY diverge from the actual page title.

#### Scenario: Stale link text after page rename
- **WHEN** page "Project A" is renamed to "Project Alpha" and had incoming links with old text
- **THEN** rendered links still display the old text `[Project A]` (stale)
- **AND** navigation still works to the renamed page (via UUID)
- **AND** user sees stale text until source is manually updated

#### Scenario: Custom link text
- **WHEN** user writes `[Custom Label](cerbo:///<uuid>)`
- **THEN** renders as `<a href="/path/to/uuid">Custom Label</a>`
- **AND** custom text is preserved even if it doesn't match the page title

### Requirement: Editor inserts the vault-relative form
Link autocomplete and attachment drops SHALL insert `cerbo:///<uuid>`.

#### Scenario: Autocomplete
- **WHEN** the user picks page `P` in link autocomplete
- **THEN** the editor SHALL insert `[P](cerbo:///<uuid-of-P>)`
