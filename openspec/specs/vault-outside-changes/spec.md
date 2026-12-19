# vault-outside-changes Specification

## Purpose
Keep the open vault's page, object and view lists in step with objects created, removed or renamed outside the desktop app (CLI, import, outside agents, git).

## Requirements

### Requirement: Lists follow objects changed outside the app
While a vault is open in the desktop app, the app SHALL notice when an object of that vault is created, removed, or has its `meta.ttl` changed outside the app (CLI, import, an outside agent through MCP, a file manager, git), and SHALL then reload the vault's page list, object list, views and prefix map, so that links, the tree, search and views show the new state without the vault being reopened. Changes that come in a burst SHALL cause one reload after the vault has been quiet briefly. Saving a page's text SHALL NOT cause a reload. Changes to a vault that is not open SHALL be ignored.

#### Scenario: Page imported from the CLI
- **WHEN** the vault is open and `cerbo import-vault` adds a page, and another page links to it with `[Imported](cerbo:///<uuid>)`
- **THEN** the link SHALL be drawn as resolved and SHALL open the imported page
- **THEN** the imported page SHALL appear in the page tree

#### Scenario: Page deleted outside the app
- **WHEN** the vault is open and a page is moved to the trash from the CLI
- **THEN** the page SHALL disappear from the page tree
- **THEN** links to it SHALL be drawn as broken

#### Scenario: Page renamed outside the app
- **WHEN** the vault is open and a page's title is changed in its `meta.ttl` outside the app
- **THEN** the page tree SHALL show the new title

#### Scenario: Many pages at once
- **WHEN** an import adds 137 pages within a second
- **THEN** the app SHALL reload its lists once after the import, not once per page

#### Scenario: Typing in a page
- **WHEN** the person types in a page and the editor saves it
- **THEN** the app SHALL NOT reload its lists because of that save
