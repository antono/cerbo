# vault-info Specification

## Purpose
TBD - created by archiving change.

## Requirements

### Requirement: Vault info layout

The Vault info dialog SHALL show the vault name as its heading and its path under it, with Copy and Show in file manager. It SHALL then show the size on disk, the object counts, and the Git section. Section headings SHALL be in normal case.

#### Scenario: Heading
- **WHEN** the user opens Vault info for the vault "Notes"
- **THEN** the dialog heading SHALL read "Notes", and the path SHALL be shown under it
### Requirement: Size breakdown

"Size on disk" SHALL show the total and one stacked bar split into: page text (`page.md`), metadata (`meta.ttl`, `annotations.ttl`, folders), databases and views (the view file, `schema.toml`, table CSVs), attachments (any other file in an object folder), trash, git history, Git LFS objects, and other files. A legend SHALL name every part that is not empty, with its size and share. Git history and LFS SHALL be counted also when the git directory is outside the vault.

#### Scenario: Attachments dominate
- **WHEN** a vault holds 137 KB of page text and a 10 MB attachment
- **THEN** the attachments part SHALL take most of the bar, and the legend SHALL list "Attachments" and "Page text" with their sizes

#### Scenario: Phone
- **WHEN** the window is 390px wide
- **THEN** the bar, its legend and the dialog's buttons SHALL be on screen or reachable by scrolling
