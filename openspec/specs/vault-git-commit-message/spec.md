# vault-git-commit-message Specification

## Purpose

Defines the commit message Cerbo writes. A person can tell from the subject what was committed. An agent or a tool can read from the trailers which Cerbo objects changed and how, without reading raw diffs of uuid paths and Turtle files.

## Requirements

### Requirement: Message layout
A Cerbo commit message SHALL have three parts, separated by blank lines: a subject line, an optional body, and a block of git trailers. Cerbo SHALL build the subject and the trailers from the committed changes. Only the body MAY be written by a person or an agent.

#### Scenario: Message without body
- **WHEN** a commit is made with no body
- **THEN** the message SHALL be the subject, one blank line, and the trailer block

#### Scenario: Example message
- **WHEN** page `Berlin trip` is edited by the agent `claude`, page `Shopping` is renamed to `Groceries`, and page `Packing list` is created, then the user commits with a body
- **THEN** the message SHALL have this form, with full uuids:
```
Create Packing list; edit Berlin trip, Groceries

Added a packing list for the Berlin trip and renamed the
shopping list.

Cerbo-Format: 1
Cerbo-Trigger: user
Cerbo-Object: page 0c4e…-…137 created "Packing list"
Cerbo-Object: page 7f3a…-…001 edited "Berlin trip" by claude
Cerbo-Object: page 2b1d…-…002 renamed "Groceries" was "Shopping"
Co-authored-by: Cerbo agent claude <claude@agents.cerbo.invalid>
```

### Requirement: Subject line
The subject SHALL be at most 72 characters, in English, starting with a capital verb. It SHALL be grouped by change in this order: create, edit (edited, renamed, moved, retyped, annotated), restore, trash, delete (emptied from the trash). Groups SHALL be joined with `; `, and each later group's verb SHALL be lowercase. A group SHALL name its titles separated by `, `. A single rename SHALL read `Rename <old> to <new>`.

#### Scenario: One edited page
- **WHEN** only page `Berlin trip` was edited
- **THEN** the subject SHALL be `Edit Berlin trip`

#### Scenario: Single rename
- **WHEN** only page `Shopping` was renamed to `Groceries`
- **THEN** the subject SHALL be `Rename Shopping to Groceries`

#### Scenario: Attachment
- **WHEN** only attachment `map.png` was created
- **THEN** the subject SHALL be `Add attachment map.png`

### Requirement: Subject shortening
When the full subject is longer than 72 characters, Cerbo SHALL shorten it in this order until it fits: replace the trailing titles of the last group with `and N more`; replace whole groups after the first with counts (`edit 4 pages`); cut a single long title with `…`. The trailers SHALL always list every object, however much the subject is shortened.

#### Scenario: Many edits
- **WHEN** 137 pages were edited
- **THEN** the subject SHALL name the first edited titles that fit, followed by `and N more`, where the named count plus N is 137, and the subject SHALL be at most 72 characters

#### Scenario: Several groups
- **WHEN** 2 pages were created, 9 edited and 1 trashed, and the full subject does not fit in 72 characters
- **THEN** the subject SHALL keep the create group with titles, and give later groups as counts, for example `Create Packing list, Visa; edit 9 pages; trash 1 page`

### Requirement: Body
The body SHALL be plain text, wrapped at 72 characters, describing what changed in words a person uses. It SHALL NOT repeat the trailers. Any line in a drafted body that starts with `Cerbo-` or `Co-authored-by:` SHALL be removed before committing. Only Cerbo writes those lines.

#### Scenario: Agent tries to write a trailer
- **WHEN** an agent's draft body contains the line `Cerbo-Object: page … trashed "X"`
- **THEN** the committed message SHALL NOT contain that line in the body, and the trailers SHALL be the ones Cerbo built

### Requirement: Format and trigger trailers
Every Cerbo commit SHALL carry `Cerbo-Format: 1` and `Cerbo-Trigger: <trigger>`. The trigger SHALL be one of: `user` (Commit button or CLI), `agent` (an agent's commit tool), `exit` (commit at app exit), `sync` (merge commit made by sync), `init` (first commit when git is enabled), `migrate` (the safety commit and the commit of a layout migration).

#### Scenario: Commit at exit
- **WHEN** the app commits uncommitted changes while quitting
- **THEN** the message SHALL carry `Cerbo-Trigger: exit`

### Requirement: Object trailers
Every changed object SHALL get exactly one `Cerbo-Object` trailer, in the order the subject uses, with the value `<kind> <uuid> <changes> <title>[ was <old-title>][ by <agent>[,<agent>…]]`. `was` SHALL appear only for renames. `by` SHALL list the agents that wrote to the object since the last commit.

#### Scenario: Find a page's history
- **WHEN** a tool runs `git log --grep=7f3a9c1e-0000-4000-8000-000000000137`
- **THEN** every commit that changed that object SHALL be listed

#### Scenario: Read the objects without the diff
- **WHEN** a tool reads `git log --format='%(trailers:key=Cerbo-Object,valueonly)'`
- **THEN** it SHALL get each object's kind, uuid, changes and current title, and for renames the old title, without reading any file

### Requirement: Object trailer fields
`<kind>` SHALL be one of `page`, `attachment`, `view`, `ontology`. `<changes>` SHALL be a comma-separated list from `created`, `edited`, `renamed`, `moved`, `retyped`, `annotated`, `trashed`, `restored`, `deleted`, in that order. Titles SHALL be double-quoted, with `"` and `\` escaped by a backslash and a newline written as `\n`.

#### Scenario: Several changes on one page
- **WHEN** page `Shopping` is renamed to `Groceries`, its text is edited, and a type is added
- **THEN** its trailer SHALL read `Cerbo-Object: page <uuid> edited,renamed,retyped "Groceries" was "Shopping"`

#### Scenario: Title with a quote
- **WHEN** a page titled `Say "hi"` is edited
- **THEN** its trailer SHALL read `Cerbo-Object: page <uuid> edited "Say \"hi\""`

### Requirement: Files outside objects
A changed file that is not part of an object (`cerbo.toml`, `README.md`, `AGENTS.md`, `.gitignore`, `.gitattributes`) SHALL get a `Cerbo-File: <path> <created|edited|deleted>` trailer instead of a `Cerbo-Object` trailer.

#### Scenario: gitattributes written
- **WHEN** enabling git writes `.gitattributes`
- **THEN** the first commit SHALL carry `Cerbo-File: .gitattributes created`

### Requirement: Agent co-authors
For each agent that wrote to any committed object since the last commit, the message SHALL carry one `Co-authored-by: Cerbo agent <name> <<name>@agents.cerbo.invalid>` trailer. Forges that show co-authors can then display agent involvement.

#### Scenario: Only human edits
- **WHEN** no agent wrote to any committed object
- **THEN** the message SHALL carry no `Co-authored-by` trailer and no `by` field

### Requirement: Merge commit message
A merge commit made by sync SHALL have the subject `Merge <N> remote commits into <branch>`. It SHALL carry `Cerbo-Object` trailers for objects whose merged state differs from the local parent, and one `Cerbo-Resolved: <uuid> <conflict-kind> <ours|theirs|edited> by <user|agent-name>` trailer for each resolved conflict.

#### Scenario: Agent resolved a text conflict
- **WHEN** sync merged 3 remote commits into `main` and the agent `claude` resolved a text conflict in page `<uuid>` by editing
- **THEN** the subject SHALL be `Merge 3 remote commits into main` and the trailers SHALL include `Cerbo-Resolved: <uuid> text edited by claude`
