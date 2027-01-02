## MODIFIED Requirements

### Requirement: Cerbo handles cerbo links on Linux

The Linux desktop packages SHALL declare `cerbo-tauri`, `cerbo-gtk` and `cerbo-rune` as handlers of the `cerbo` URL scheme (`x-scheme-handler/cerbo`), each passing the link as the program's argument.

#### Scenario: Desktop file declares the scheme
- **WHEN** the desktop packages are built
- **THEN** `share/applications/cerbo-tauri.desktop`, `share/applications/info.antono.cerbo.gtk.desktop` and `share/applications/cerbo-rune.desktop` SHALL each contain `MimeType=x-scheme-handler/cerbo;` and an `Exec` line ending in `%u`, and SHALL pass `desktop-file-validate`
