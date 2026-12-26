# cli-json-output Specification

## Purpose
Define the machine-readable `--json` output of the `cerbo` CLI.
## Requirements
### Requirement: CLI SHALL support --json flag on all commands as per-component option
The CLI SHALL accept a `--json` flag on each command and subcommand individually (not as a global flag), except the `mcp` server and the `git merge-ttl` merge driver. When present, stdout SHALL hold valid JSON only, with no additional text, decorations, or log messages. The `--json` flag SHALL appear in the help text for each command that supports it.

#### Scenario: Add --json flag to vault list command
- **WHEN** user runs `cerbo vault list --json`
- **THEN** the output SHALL be a valid JSON array of vault objects with fields: id, name, path, is_auto, missing
- **AND** no other text SHALL be printed to stdout
- **AND** `cerbo vault list --help` SHALL show `--json` option

#### Scenario: Add --json flag to vault add command
- **WHEN** user runs `cerbo vault add "Test" /path/to/test.cerbo --json`
- **THEN** the output SHALL be a valid JSON object of the added vault with fields: id, name, path, is_auto
- **AND** no other text SHALL be printed to stdout
- **AND** `cerbo vault add --help` SHALL show `--json` option

#### Scenario: Add --json flag to vault remove command
- **WHEN** user runs `cerbo vault remove <vault> --json`
- **THEN** the output SHALL be a valid JSON object with field: success (boolean) and message (string)
- **AND** no other text SHALL be printed to stdout
- **AND** `cerbo vault remove --help` SHALL show `--json` option

#### Scenario: Add --json flag to vault active command
- **WHEN** user runs `cerbo vault active <id> --json`
- **THEN** the output SHALL be a valid JSON object with field: success (boolean) and message (string)
- **AND** no other text SHALL be printed to stdout
- **AND** `cerbo vault active --help` SHALL show `--json` option

#### Scenario: Add --json flag to page list command
- **WHEN** user runs `cerbo page list --json`
- **THEN** the system SHALL use the vault around the current directory, else the active vault, else the only registered vault
- **AND** the output SHALL be a valid JSON array of page objects with fields: uuid, title, virtualPath (string, or null at the root)
- **AND** no other text SHALL be printed to stdout
- **AND** `cerbo page list --help` SHALL show `--json` option

#### Scenario: Page list of a chosen vault
- **WHEN** user runs `cerbo page list --vault <id> --json`
- **THEN** the output SHALL be a valid JSON array of the pages of that vault, with fields: uuid, title, virtualPath
- **AND** no other text SHALL be printed to stdout
- **AND** `cerbo page list --help` SHALL show `--json` option

#### Scenario: Add --json flag to page create command
- **WHEN** user runs `cerbo page create "Page Title" --json`
- **THEN** the output SHALL be a valid JSON object with field: uuid (string)
- **AND** no other text SHALL be printed to stdout
- **AND** `cerbo page create --help` SHALL show `--json` option

#### Scenario: Add --json flag to page read command
- **WHEN** user runs `cerbo page read <uuid> --json`
- **THEN** the output SHALL be a valid JSON object with field: content (string)
- **AND** no other text SHALL be printed to stdout
- **AND** `cerbo page read --help` SHALL show `--json` option

#### Scenario: Add --json flag to page write command
- **WHEN** user runs `cerbo page write <uuid> "content" --json`
- **THEN** the output SHALL be a valid JSON object with field: success (boolean) and message (string)
- **AND** no other text SHALL be printed to stdout
- **AND** `cerbo page write --help` SHALL show `--json` option

#### Scenario: Add --json flag to page delete command
- **WHEN** user runs `cerbo page delete <uuid> --json`
- **THEN** the output SHALL be a valid JSON object with field: success (boolean) and message (string)
- **AND** no other text SHALL be printed to stdout
- **AND** `cerbo page delete --help` SHALL show `--json` option

#### Scenario: Add --json flag to page move command
- **WHEN** user runs `cerbo page move <uuid> notes/rust --json`
- **THEN** the output SHALL be a valid JSON object with fields: uuid (string), virtualPath (string or null)
- **AND** no other text SHALL be printed to stdout
- **AND** `cerbo page move --help` SHALL show `--json` option

#### Scenario: Add --json flag to page backlinks command
- **WHEN** user runs `cerbo page backlinks <uuid> --json`
- **THEN** the output SHALL be a valid JSON array of objects with fields: uuid, title, objectType
- **AND** no other text SHALL be printed to stdout
- **AND** `cerbo page backlinks --help` SHALL show `--json` option

#### Scenario: Add --json flag to resolve command
- **WHEN** user runs `cerbo resolve <uuid> --json`
- **THEN** the output SHALL be a valid JSON object with field: path (string)
- **AND** no other text SHALL be printed to stdout
- **AND** `cerbo resolve --help` SHALL show `--json` option

#### Scenario: Add --json flag to index command
- **WHEN** user runs `cerbo index --json`
- **THEN** the output SHALL be a valid JSON object with the indexing statistics: pages_processed, links_found, annotations_found, triples, slugs_backfilled, legacy_backrefs_removed, path_errors, collisions, errors, vault_errors, and embedded when `--embeddings` is given
- **AND** no other text SHALL be printed to stdout
- **AND** `cerbo index --help` SHALL show `--json` option

#### Scenario: Add --json flag to info command
- **WHEN** user runs `cerbo info --json`
- **THEN** the output SHALL be a valid JSON object with fields: config_dir (string), cache_dir (string), vaults (array of objects with id, name, path, page_count, is_auto)
- **AND** no other text SHALL be printed to stdout
- **AND** `cerbo info --help` SHALL show `--json` option

#### Scenario: Commands without --json flag remain unchanged
- **WHEN** user runs any command without `--json` flag
- **THEN** the output SHALL remain in the current human-readable format
- **AND** the behavior SHALL NOT change from current implementation

#### Scenario: Invalid JSON output SHALL NOT occur
- **WHEN** a command with `--json` flag encounters an error
- **THEN** the output SHALL be a valid JSON object with fields: error (boolean), message (string), code (optional integer)
- **AND** the exit code SHALL be non-zero

