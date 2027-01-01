## MODIFIED Requirements

### Requirement: Linux release artifacts
The system SHALL build a Linux `deb` release artifact of the desktop app, named `cerbo-tauri_<version>_amd64.deb`.

#### Scenario: Linux artifacts are built
- **WHEN** the workflow runs on a Linux runner for a release tag
- **THEN** the workflow SHALL produce the `deb` artifact for upload

### Requirement: Installation instructions included
The system SHALL include concise installation instructions for the `cerbo-tauri` application and the `cerbo` CLI in the GitHub Release body.

#### Scenario: Instructions are shown
- **WHEN** the GitHub Release is created
- **THEN** the release body SHALL include installation instructions for Nix-based and Debian-based systems
