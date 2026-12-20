## MODIFIED Requirements

### Requirement: Vault objects in replies are links

The agent SHALL be told, in its MCP server instructions and its `usage` guide, the vault's id and to write every page, attachment, view or vocabulary it names in a reply as a `[title](cerbo://<vault>/<uuid>)` link with a UUID taken from a tool result, so that the link opens from any application where `cerbo:` links reach Cerbo. Page text SHALL keep the `cerbo:///<uuid>` form. When the daemon does not report the vault id, the instructions SHALL ask for `[title](cerbo:///<uuid>)`. Clicking a `cerbo:` link in a reply SHALL open the object as a page link does: a page in the editor, an attachment in its default application, a view in the sidebar, the vocabulary of a `…#Term` link. A link to an object of another registered vault SHALL switch to that vault first.

#### Scenario: Instructions name the vault
- **WHEN** an agent connects to the MCP server of vault `W`
- **THEN** the server instructions SHALL contain `W` and the link form `cerbo://W/<uuid>`

#### Scenario: Open a page from a reply
- **WHEN** the user clicks `[Trip](cerbo:///P)` or `[Trip](cerbo://W/P)` in a reply and `P` is a page of the open vault `W`
- **THEN** page `P` SHALL open in the editor

#### Scenario: Open an attachment from a reply
- **WHEN** the user clicks a link to an attachment of the open vault
- **THEN** the file SHALL open in its default application

#### Scenario: Object of another vault
- **WHEN** the user clicks `cerbo://W/P` and `W` is another registered vault
- **THEN** Cerbo SHALL switch to `W` and open `P`
