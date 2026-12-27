# os-link-handler Specification

## Purpose

TBD - created by archiving change open-cerbo-links-from-os. Update Purpose after archive.

## Requirements

### Requirement: Cerbo handles cerbo links on Linux

The Linux desktop package SHALL declare `cerbo-desktop` as the handler of the `cerbo` URL scheme (`x-scheme-handler/cerbo`), passing the link as the program's argument.

#### Scenario: Desktop file declares the scheme
- **WHEN** the desktop package is built
- **THEN** `share/applications/cerbo-desktop.desktop` SHALL contain `MimeType=x-scheme-handler/cerbo;` and an `Exec` line ending in `%u`, and SHALL pass `desktop-file-validate`

### Requirement: Open a link given at launch

`cerbo-desktop <link>` SHALL open the object the link names once the app has loaded, the way a `cerbo:` link in a page opens it. `cerbo://<vault>/<uuid>` of another registered vault SHALL switch to that vault first; `cerbo:///<uuid>` SHALL name an object of the vault that opens.

#### Scenario: Start with a link
- **WHEN** no Cerbo window runs and the person opens `cerbo://W/P`, `W` a registered vault and `P` a page in it
- **THEN** Cerbo SHALL start, open vault `W` and show page `P`

#### Scenario: Link to an unknown vault
- **WHEN** the link names a vault that is not registered
- **THEN** Cerbo SHALL start and show an error naming the vault id

#### Scenario: Not an object link
- **WHEN** the argument is not a `cerbo:` object link (for example `cerbo://system/guide/usage`)
- **THEN** Cerbo SHALL start as without a link and show an error that it cannot open it

### Requirement: Hand a link to the running app

When a Cerbo window already runs, a launch with a link SHALL hand the link to it and exit without opening a second window. The running window SHALL come to the front and open the object. A launch without a link SHALL start a new window as before.

#### Scenario: Cerbo is running
- **WHEN** Cerbo runs and the person opens `cerbo://W/P`
- **THEN** the running window SHALL come to the front and show `P` of `W`, and no second window SHALL open

#### Scenario: Stale socket
- **WHEN** the hand-off socket file exists but no Cerbo runs (it crashed)
- **THEN** the launch SHALL start Cerbo normally and open the link
