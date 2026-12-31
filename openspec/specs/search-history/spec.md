# search-history Specification

## Purpose

Which objects the person opened from the search box on this device, and how that history ranks them in later searches.

## Requirements

### Requirement: Record objects opened from search
Every time an object is opened from the search box (Objects or Text mode), the app SHALL record the object's uuid and the time in the vault's search history on this device. Opening an object any other way (tree, link, backlinks, tabs) SHALL NOT be recorded. Recording SHALL never delay opening the object, and a failed write SHALL only be logged.

#### Scenario: Opened from search
- **WHEN** the user opens "Groceries" from the search box
- **THEN** the search history holds one visit to "Groceries" at that time

#### Scenario: Opened from the tree
- **WHEN** the user opens "Groceries" by clicking it in the sidebar tree
- **THEN** the search history does not change

### Requirement: Frecency rank
Each object's rank SHALL be the sum over its last 10 recorded visits of a weight by the visit's age: 100 within 4 days, 70 within 14 days, 50 within 31 days, 30 within 90 days, 10 older. A higher rank SHALL come first. Equal ranks SHALL be ordered by the latest visit, newest first.

#### Scenario: Frequent beats one-off
- **WHEN** "Groceries" was opened from search five times this week and "Tax 2025" once today
- **THEN** "Groceries" ranks above "Tax 2025"

#### Scenario: Old visits fade
- **WHEN** "Old project" was opened ten times four months ago and "Groceries" twice today
- **THEN** "Groceries" ranks above "Old project"

### Requirement: Search history is per vault and per device
The search history SHALL be kept per vault, in the vault's cache folder on this device (`<cache>/<vault id>/search-history.toml`), never in the vault folder or in git. It SHALL keep at most 200 objects, dropping the lowest ranked when full, and at most 10 visits per object. A missing or unreadable file SHALL count as an empty history and be replaced on the next write.

#### Scenario: Not synced
- **WHEN** the user opens pages from search and then syncs the vault with git
- **THEN** the commit contains no search history

#### Scenario: Broken file
- **WHEN** `search-history.toml` holds invalid TOML and search opens
- **THEN** search opens with no history, and the next opened hit writes a valid file

### Requirement: Clear search history
The command "Clear search history" SHALL forget the open vault's search history on this device. After it, the empty search box SHALL list objects in the order it uses without history.

#### Scenario: Clear
- **WHEN** the user runs "Clear search history" and opens search
- **THEN** the pages are listed in vault order, with no history first
