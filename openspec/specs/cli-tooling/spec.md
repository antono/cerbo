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

### Requirement: Command-line page move
The `cerbo` CLI SHALL provide `cerbo page move <UUID> <PATH> [--json]` to set a page's `cerbo:virtualPath`, and `cerbo page move <UUID> --root [--json]` to clear it. `PATH` and `--root` are mutually exclusive and one is required. On success the command prints `Moved <uuid> to <path>` (or `to root`); with `--json`, `{"uuid": ..., "virtualPath": <string or null>}`. Validation failures and unknown UUIDs exit non-zero with the reason on stderr.

#### Scenario: Move a page from the CLI
- **WHEN** user runs `cerbo page move <uuid> notes/rust`
- **THEN** the page's `meta.ttl` contains `cerbo:virtualPath "notes/rust"`
- **THEN** stdout is `Moved <uuid> to notes/rust`

#### Scenario: Move to root with --json
- **WHEN** user runs `cerbo page move <uuid> --root --json`
- **THEN** the `cerbo:virtualPath` predicate is removed
- **THEN** stdout is only `{"uuid": "<uuid>", "virtualPath": null}`

#### Scenario: Invalid path
- **WHEN** user runs `cerbo page move <uuid> notes/`
- **THEN** the command exits non-zero
- **THEN** stderr names the validation rule and `meta.ttl` is unchanged

#### Scenario: Both PATH and --root
- **WHEN** user runs `cerbo page move <uuid> notes --root`
- **THEN** the command exits non-zero with a clap usage error

#### Scenario: Unknown UUID
- **WHEN** user runs `cerbo page move 00000000-0000-0000-0000-000000000000 notes`
- **THEN** the command exits non-zero with "Object not found" on stderr

### Requirement: Command-line folder rename
The `cerbo` CLI SHALL provide `cerbo folder rename <OLD> <NEW> [--json]` to replace the prefix `OLD` with `NEW` on every page whose path is `OLD` or starts with `OLD/`. On success it prints `Renamed <old> to <new> (<n> pages)`; with `--json`, `{"from": ..., "to": ..., "pages": <n>}`.

#### Scenario: Rename a folder from the CLI
- **WHEN** pages exist at `notes`, `notes/rust` and `other`
- **AND** user runs `cerbo folder rename notes archive`
- **THEN** those pages now have paths `archive`, `archive/rust` and `other`
- **THEN** stdout is `Renamed notes to archive (2 pages)`

#### Scenario: Folder rename with no matching pages
- **WHEN** user runs `cerbo folder rename nothing here`
- **THEN** the command exits zero and reports `0 pages`

#### Scenario: Invalid new prefix
- **WHEN** user runs `cerbo folder rename notes "/archive"`
- **THEN** the command exits non-zero before writing any page

### Requirement: Page list reports virtual paths
`cerbo page list` SHALL show each page's virtual path, and `cerbo page list --json` SHALL include a `virtualPath` field (string or null) in every entry.

#### Scenario: Text listing shows the path
- **WHEN** a page has `cerbo:virtualPath "notes/rust"`
- **THEN** `cerbo page list` prints its line as `<uuid>: <title> [notes/rust]`
- **THEN** a page with no path prints as `<uuid>: <title>` with no suffix

#### Scenario: JSON listing includes virtualPath
- **WHEN** user runs `cerbo page list --json`
- **THEN** each object has `uuid`, `title` and `virtualPath`

### Requirement: Command-line folder list

The `cerbo` CLI SHALL provide `cerbo folder list [--json]` printing the
ordered tree: two spaces of indent per level, folders as `name/`, pages as
`Title  <uuid>`. With `--json` it prints nested nodes
`{"kind": "folder", "name", "path", "pinned", "children"}` and
`{"kind": "page", "uuid", "title"}`.

#### Scenario: List the ordered tree
- **WHEN** the root order is `["<Home uuid>", "notes/"]` and "Ownership" lives at `notes`
- **AND** user runs `cerbo folder list`
- **THEN** stdout is `Home  <Home uuid>`, then `notes/`, then `  Ownership  <uuid>`

### Requirement: Command-line folder create

The `cerbo` CLI SHALL provide `cerbo folder create <PATH> [--json]` to pin a
new folder. On success it prints `Created folder <path>`; errors go to stderr
with a non-zero exit code.

#### Scenario: Create a folder
- **WHEN** user runs `cerbo folder create inbox`
- **THEN** stdout is `Created folder inbox`
- **THEN** `cerbo folder list` shows `inbox/`

### Requirement: Command-line folder delete

The `cerbo` CLI SHALL provide `cerbo folder delete <PATH> [--json]` to delete
an empty folder. On success it prints `Deleted folder <path>`; a folder with
pages is refused on stderr with a non-zero exit code.

#### Scenario: Delete an empty folder
- **WHEN** `inbox` is pinned and empty
- **AND** user runs `cerbo folder delete inbox`
- **THEN** stdout is `Deleted folder inbox` and `inbox/` is gone from `cerbo folder list`

#### Scenario: Delete a non-empty folder
- **WHEN** a page lives at `notes`
- **AND** user runs `cerbo folder delete notes`
- **THEN** the command exits non-zero with "folder is not empty: notes (1 pages)" on stderr

### Requirement: Command-line folder order

The `cerbo` CLI SHALL provide `cerbo folder order <PATH|--root> <ENTRY>...
[--json]` to set the order of a folder's children. An entry is a page UUID or
a child folder name, with or without a trailing `/`. On success it prints
`Ordered <path|root> (<n> entries)`.

#### Scenario: Order with folder names
- **WHEN** user runs `cerbo folder order --root notes <Home uuid>`
- **THEN** stdout is `Ordered root (2 entries)`
- **THEN** the stored root order is `["notes/", "<Home uuid>"]`

### Requirement: Command-line vault import
The `cerbo` CLI SHALL provide `cerbo import-vault <DIR> [--from
obsidian|tolaria] [--vault <ID> | --new <PATH> [--name <NAME>]] [--force]
[--dry-run] [--json]`, behaving as the `vault-import` capability describes,
and the man page SHALL document it. `cerbo import <URL>` SHALL keep its
current behaviour.

#### Scenario: Help lists the command
- **WHEN** user runs `cerbo --help`
- **THEN** `import-vault` is listed next to `import` and `import-ontology`

#### Scenario: Man page section
- **WHEN** user runs `man cerbo`
- **THEN** an `import-vault` section describes every option and gives an Obsidian and a Tolaria example

#### Scenario: Conflicting target flags
- **WHEN** user passes both `--vault` and `--new`
- **THEN** the command exits non-zero with a usage error and writes nothing

#### Scenario: URL import unchanged
- **WHEN** user runs `cerbo import https://example.com/article`
- **THEN** a Source object is created as before
