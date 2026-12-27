# vault-guide-files Specification

## Purpose
Gives every vault two files at its root: `README.md`, which tells a person what the vault holds and how to find pages (it is what a forge shows on the repository page), and `AGENTS.md`, which tells an agent how the vault is laid out and how to work with it. Cerbo keeps its own block in each file up to date and never touches the rest.

## Requirements

### Requirement: Cerbo blocks
`README.md` and `AGENTS.md` SHALL each hold one Cerbo block, starting with the line `<!-- cerbo:begin -->` and ending with the line `<!-- cerbo:end -->`. Cerbo SHALL write only between these markers. Text outside the block SHALL belong to the user, and Cerbo SHALL keep it byte for byte.

#### Scenario: User text kept
- **WHEN** the user has written an introduction above the block and notes below it in `README.md`, and Cerbo updates the block
- **THEN** the text above and below the block SHALL be unchanged

#### Scenario: Missing markers
- **WHEN** `README.md` exists without Cerbo markers
- **THEN** Cerbo SHALL append a block at the end of the file, after one blank line, and SHALL NOT change the existing text

#### Scenario: Missing file
- **WHEN** `AGENTS.md` does not exist in a vault
- **THEN** Cerbo SHALL create it holding only the Cerbo block

#### Scenario: Broken markers
- **WHEN** a file has a begin marker without an end marker, or more than one block
- **THEN** Cerbo SHALL NOT write to that file, and SHALL report the problem with the file name
### Requirement: README block
The README block SHALL hold the vault name and a page index for people. The index SHALL list pages by folder, each as its title linking to `vault/<uuid>/page.md` by relative path, so the links work on a forge. The index SHALL list at most 1000 pages and then say how many more there are. Trashed objects SHALL NOT be listed.

#### Scenario: Index on a forge
- **WHEN** the vault is pushed to a forge and a person clicks a title in the rendered `README.md`
- **THEN** the forge SHALL open that page's `page.md`

#### Scenario: Large vault
- **WHEN** a vault has 1137 pages
- **THEN** the index SHALL list 1000 pages and end with a line saying 137 more pages are not listed
### Requirement: AGENTS block
The AGENTS block SHALL tell an agent:
- the vault layout (`cerbo.toml`, `vault/<uuid>/` with `page.md`, `meta.ttl` and `annotations.ttl`, `trash/`);
- that pages link with `cerbo:///<uuid>`;
- that it should change the vault through the `cerbo` CLI or the Cerbo MCP tools rather than by editing files by hand;
- where the commit message format with `Cerbo-*` trailers is described.

The block SHALL hold no data about the pages themselves.

#### Scenario: Agent opens a cloned vault
- **WHEN** a coding agent starts in a cloned vault and reads `AGENTS.md`
- **THEN** it SHALL find the layout, the link form and the instruction to use the `cerbo` CLI or MCP tools
### Requirement: When blocks are updated
The README block SHALL be updated when a page is created, renamed, moved, trashed or restored. Edits to page content alone SHALL NOT change it. The AGENTS block SHALL be updated only when its text changes, for example on a Cerbo upgrade. A write SHALL happen only when the block's new text differs from the old.

#### Scenario: Content edit
- **WHEN** the user edits the text of a page without renaming it
- **THEN** `README.md` SHALL NOT be written

#### Scenario: Rename
- **WHEN** page `Shopping` is renamed to `Groceries`
- **THEN** the README index SHALL list `Groceries` and not `Shopping`
### Requirement: Guide files are not pages
`README.md` and `AGENTS.md` SHALL NOT be vault objects. They SHALL NOT appear in page listings, search or the graph, and SHALL NOT be indexed.

#### Scenario: Search
- **WHEN** the user searches for a word that appears only in `README.md`
- **THEN** no result SHALL be returned for it
