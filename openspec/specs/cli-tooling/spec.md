# CLI Tooling

## Purpose
Provide a command-line interface for managing vaults and pages, enabling automation and terminal-centric workflows.

## Requirements

### Requirement: Command-line page creation
The `cerbo` CLI SHALL allow creating a new page with `cerbo page create <TITLE>`. The vault is the one around the current directory, else the active vault, else the only registered vault.

#### Scenario: Create a page from CLI
- **WHEN** user runs `cerbo page create "My New Page"`
- **THEN** a new folder `vault/<uuid>/` is created and contains `page.md` with the title as an H1
- **AND** the UUID of the page is printed

### Requirement: Command-line vault management
The `cerbo` CLI SHALL allow listing, adding, and removing vaults.

#### Scenario: List vaults from CLI
- **WHEN** user runs `cerbo vault list`
- **THEN** the system prints a list of all registered vaults, from `vaults.toml` (added by hand) and `vaults.auto.toml` (auto-registered)

#### Scenario: Add a vault from CLI
- **WHEN** user runs `cerbo vault add <NAME> <PATH>` for a vault folder
- **THEN** the vault is registered under that name and its ID is printed

#### Scenario: Remove a vault from CLI
- **WHEN** user runs `cerbo vault remove <VAULT>`
- **THEN** the vault is removed from the registry
- **AND** its files are kept
