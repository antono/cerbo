## MODIFIED Requirements

### Requirement: Cerbo handles cerbo links on Linux

The Linux desktop package SHALL declare `cerbo-tauri` as the handler of the `cerbo` URL scheme (`x-scheme-handler/cerbo`), passing the link as the program's argument.

#### Scenario: Desktop file declares the scheme
- **WHEN** the desktop package is built
- **THEN** `share/applications/cerbo-tauri.desktop` SHALL contain `MimeType=x-scheme-handler/cerbo;` and an `Exec` line ending in `%u`, and SHALL pass `desktop-file-validate`

### Requirement: Open a link given at launch

`cerbo-tauri <link>` SHALL open the object the link names once the app has loaded, the way a `cerbo:` link in a page opens it. `cerbo://<vault>/<uuid>` of another registered vault SHALL switch to that vault first; `cerbo:///<uuid>` SHALL name an object of the vault that opens.

#### Scenario: Start with a link
- **WHEN** no Cerbo window runs and the person opens `cerbo://W/P`, `W` a registered vault and `P` a page in it
- **THEN** Cerbo SHALL start, open vault `W` and show page `P`

#### Scenario: Link to an unknown vault
- **WHEN** the link names a vault that is not registered
- **THEN** Cerbo SHALL start and show an error naming the vault id

#### Scenario: Not an object link
- **WHEN** the argument is not a `cerbo:` object link (for example `cerbo://system/guide/usage`)
- **THEN** Cerbo SHALL start as without a link and show an error that it cannot open it
