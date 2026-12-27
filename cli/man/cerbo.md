# NAME

cerbo - Semantic knowledge management tool for agents and humans

# SYNOPSIS

`cerbo [OPTIONS] <COMMAND>`

# DESCRIPTION

Cerbo is a local-first markdown wiki tool designed for both human and AI agent workflows. It uses a UUID-based storage model where all content objects are stored as directories named by UUID, making it easy to reference and link between objects.

The tool supports managing multiple vaults (workspaces), creating and editing pages with markdown content, and working with ontologies (Schema.org, FOAF) for semantic markup using the HackMD annotation syntax `[Text]{prefix:Type}`.

# VAULT AUTO-DISCOVERY

`page`, `folder`, `view`, `resolve`, `import-ontology` and `git` detect the vault from the current working directory, without requiring a `--vault` flag, and fall back as listed below. `index`, `sparql`, `search`, `similar` and `symlink` use `--vault <PATH>` or the current directory only. At startup, cerbo walks up from the current directory looking for an ancestor directory containing `cerbo.toml`, stopping at a mount-point boundary. If found, that vault is used for the invocation. A `cerbo.toml` that does not parse or has no `id` is an error naming the file. A folder with the old layout (`.cerbo/vault.toml` and no `cerbo.toml`) also stops the walk: it is not opened as a vault, and commands that use it fail with a pointer to `cerbo migrate` (registry commands such as `cerbo vault list` print it as a warning).

Vault resolution priority (highest to lowest):

1. Explicit `--vault` flag (where available)
2. Vault discovered from current working directory (walk-up)
3. Active vault set via `cerbo vault active <ID>`
4. Single registered vault fallback (when only one vault is registered)
5. Error: not a cerbo vault (or any parent up to mount point)

If the current directory is inside a vault that has not been registered with `cerbo vault add`, it is automatically recorded in `vaults.auto.toml` (silently, no output) under the id in its `cerbo.toml`, and immediately used for the current invocation. Auto-registered vaults appear in `cerbo vault list` with an `(auto)` marker. When the vault cannot be registered (its id already belongs to another registered folder, so it looks like a copy of that vault), cerbo prints `warning: vault at <path> is not registered; run 'cerbo vault add'` with the reason, and does not use the folder: resolution falls through to the active vault and then the single registered vault. Commands that work on a vault folder rather than a registered vault (`index`, `sparql`, `search`, `similar`, `symlink`) still use it. A folder whose `cerbo.toml` cannot be read is not skipped: the command fails naming the file. An old-layout vault is never auto-registered, nor is one inside a temporary folder (`/tmp`, `/var/tmp` or `$TMPDIR`, such as a test's or an agent's scratch folder): commands run there still use it, but it does not linger in `cerbo vault list` after the folder is cleaned up. `cerbo vault add` still registers such a vault by hand.

# GUIDE FILES

Every vault has two guide files at its root: `README.md` for people (a forge shows it on the repository page) and `AGENTS.md` for coding agents. Each holds one Cerbo block, from the line `<!-- cerbo:begin -->` to the line `<!-- cerbo:end -->`. Cerbo writes only between these lines; text above and below the block is yours and is kept byte for byte, line endings (LF or CRLF) included. A file without the markers gets the block appended after one blank line; a missing file is created holding only the block. A file with a begin line and no end line, an end line before the begin line, or more than one block is not written at all: the command still succeeds and prints `Warning: README.md was not updated: ...` on stderr, naming the file. A change made through the daemon carries the same messages in a `warnings` field of its reply (an MCP tool's result shows it to the agent), and the CLI prints them on stderr. A UTF-8 byte order mark at the start of a file is kept, and the markers are found after it.

The README block holds the vault's name and its pages by folder, root pages first, each title linking to `vault/<uuid>/page.md` by relative path, so the links work on a forge. It lists at most 1000 pages, then says how many more are not listed; trashed pages are not listed. The name is the heading (`# ...`) at the top of the block: the first time the block is written it is the vault's registry name, or else the vault folder's name without `.cerbo`, and from then on the heading already in the block is kept, so clones of the vault in folders with other names write the same block (change the heading in the block to rename the vault there). It is brought up to date when a page is created, renamed, moved (also by a folder rename), trashed or restored, and after an import; editing a page's text never writes it. The AGENTS block describes the vault layout, the `cerbo:///<uuid>` link form, that the vault is changed through `cerbo` or the Cerbo MCP tools rather than by hand, and that the commit message format is described under COMMIT MESSAGES; it holds nothing about the pages and changes only with Cerbo itself. After a Cerbo upgrade it is brought up to date when the desktop app opens the vault, when `cerboid` starts serving it, on `cerbo index` (all vaults or `--vault`), and on the next change that updates the README block. Either file is written only when its block's text changes.

The guide files are not vault objects: they are not listed by `cerbo page list`, found by `search`, `similar` or the MCP `search_text`, or part of the RDF graph.

# COMMIT MESSAGES

A vault is meant to be kept in git (see STORAGE). The commits Cerbo makes carry a message it builds itself, so a person can tell from the subject what changed and an agent or a tool can read from the trailers which objects changed, without reading diffs of uuid paths and Turtle files. `cerbo git init` makes the first commit (`Cerbo-Trigger: init`, every object as `created`, a `Cerbo-File` trailer per root file) and `cerbo git commit` the later ones (`Cerbo-Trigger: user`, or `agent` when an agent commits through the daemon); see the `git` command. `cerbo git log` reads the trailers back.

A message is a subject line, an optional body, and a block of git trailers, separated by blank lines. Cerbo builds the subject and the trailers from the committed changes; only the body is written by a person or an agent.

```
Create Packing list; edit Berlin trip, Groceries

Added a packing list for the Berlin trip and renamed the
shopping list.

Cerbo-Format: 1
Cerbo-Trigger: user
Cerbo-Object: page <uuid> created "Packing list"
Cerbo-Object: page <uuid> edited "Berlin trip" by claude
Cerbo-Object: page <uuid> renamed "Groceries" was "Shopping"
Co-authored-by: Cerbo agent claude <claude@agents.cerbo.invalid>
```

- `Cerbo-Format: 1` and `Cerbo-Trigger: <trigger>` are on every Cerbo commit. The trigger is `user` (Commit button or CLI), `agent` (an agent's commit tool), `exit` (commit at app exit), `sync` (merge commit made by sync), `init` (first commit when git is enabled), `migrate` (the safety commit and the commit of a layout migration) or `memory` (one memory an agent wrote or deleted, committed on its own).
- `Cerbo-Object: <kind> <uuid> <changes> "<title>"[ was "<old-title>"][ by <agent>[,<agent>...]]`, one per changed object. `<kind>` is `page`, `attachment`, `view`, `ontology`, `database`, `canvas` or `memory`; `<changes>` is a comma-separated list from `created`, `edited`, `renamed`, `moved`, `retyped`, `annotated`, `trashed`, `restored`, `deleted`, in that order. Titles are double-quoted; a double quote or a backslash in a title is escaped with a backslash, and a newline is written as a backslash followed by `n`. `was` appears only for renames; `by` names the agents that wrote to the object since the last commit.
- `Cerbo-File: <path> <created|edited|deleted>` for a changed file that is not part of an object (`cerbo.toml`, `README.md`, `AGENTS.md`, `.gitignore`, `.gitattributes`, `mcp.toml`).
- `Cerbo-Resolved: <uuid> <conflict-kind> <ours|theirs|edited> by <user|agent>` for each conflict resolved in a merge commit made by sync.
- `Co-authored-by: Cerbo agent <name> <<name>@agents.cerbo.invalid>` for each agent that wrote to a committed object.

Only Cerbo writes these trailers: a line starting with `Cerbo-` or `Co-authored-by:` in a body written by a person or an agent is removed before committing. To read the objects a commit changed, use `git log --format='%(trailers:key=Cerbo-Object,valueonly)'`; to find an object's history, `git log --grep=<uuid>`.

# COMMANDS

## init

`cerbo init NAME` creates a new vault in the folder `<slug>.cerbo` in the current directory (see **Vault Folder Names** under STORAGE; `cerbo init "My Notes"` makes `my-notes.cerbo/`), with `NAME` as the heading of its README block. It fails, writing nothing, when that folder exists and holds anything but `.git`, when the name has no letter or digit, or when the current directory is inside a vault. The new vault is not registered here: the first command run inside it registers it (see VAULT AUTO-DISCOVERY). In the new folder it creates `cerbo.toml` with a fresh v4 UUID in `id` and empty `[prefixes]` (see VAULT IDENTITY), the `vault/` and `trash/` directories, bundles standard ontologies (Schema.org, FOAF) as objects in `vault/` with `[prefixes.schema]` and `[prefixes.foaf]` in `cerbo.toml`, adds `/cerbo/` to `.gitignore`, and writes `README.md` and `AGENTS.md` with their Cerbo blocks (see GUIDE FILES). No `.cerbo/` directory is created, and `trash/` is not ignored: trashed pages are vault data. A `.gitignore` that already exists gets a commented section with `/cerbo/` appended; one that already has the line is left alone.

`cerbo init` without `NAME` works on the vault around the current directory, and fails outside one, saying to give a name. Re-running `cerbo init` on an existing vault leaves its objects and `cerbo.toml` alone (custom prefixes are kept), but still tops up the `.gitignore` entry without duplicating or reordering anything, and brings the Cerbo blocks of `README.md` and `AGENTS.md` up to date (a file is written only when its block changes). In a folder with the old `.cerbo/` layout and no `cerbo.toml`, `cerbo init` fails, changes nothing and points to `cerbo migrate`.

On success it prints one `Bundled <name> ontology with UUID: <uuid>` line per bundled ontology and then `Vault initialized in <path>`, the path of the new folder; on an existing vault it prints `Vault already initialized in <path>`. With `--json` it prints `{"message": "Vault initialized with bundled ontologies", "success": true}`, and on an existing vault `{"message": "Vault already initialized", "success": true}`. The new vault looks like this (see STORAGE):

```
cerbo.toml  vault/  trash/  README.md  AGENTS.md  .gitignore
```

Usage: `cerbo init [NAME] [OPTIONS]`

Arguments:
- `NAME` - Name of the new vault; its folder is `<slug>.cerbo` in the current directory. Without it, the vault around the current directory is brought up to date

Options:
- `--json` - Output result as JSON

## migrate

Convert a vault from the old layout, where everything sat under a hidden `.cerbo/` folder, to the flat layout (see STORAGE). `.cerbo/vault.toml` (the id) and the `[prefixes.*]` of `.cerbo/ontology-map.toml` become `cerbo.toml`; `.cerbo/objects/<uuid>/` becomes `vault/<uuid>/`, `.cerbo/trash/` becomes `trash/`, and the sidebar layout in `.cerbo/tree.toml` becomes the "All notes" default view object in `vault/<uuid>/` (see `folder`). The `/.cerbo/trash/` line leaves `.gitignore` (the trash is committed now) and `/cerbo/` stays in it, `README.md` and `AGENTS.md` get their Cerbo blocks (see GUIDE FILES), and the empty `.cerbo/` is removed. Each object folder is moved with one rename, so ids and files are kept byte for byte. A vault from before vault ids (no `.cerbo/vault.toml`) gets the id it is registered under, or a fresh one. A registered vault stays registered at the same path with the same id, and its semantic index is rebuilt before the next query.

Apart from `cerbo migrate`, no command reads the old layout: every other command run on an old-layout vault fails with an error naming `cerbo migrate`, and the desktop app shows a migration dialog before it opens such a vault (Create repository and migrate, Migrate, or Cancel; see **Git safety commit** below).

**Nothing is overwritten.** Before moving anything, the command checks the target paths: when `cerbo.toml`, a non-empty `vault/` or `trash/` (or a `tree.toml` or `.cerbo-import-staging/`) already exists at the vault root, it fails naming them, and nothing is moved. It also fails, moving nothing, when `.cerbo/` holds a file it does not know (anything but `vault.toml`, `ontology-map.toml`, `objects/`, `trash/`, `tree.toml`, `import-staging/` and `migrate.toml`; the `index.json` file of older builds is not read by anything and is removed with `.cerbo/`), or when `.cerbo/vault.toml` or `.cerbo/ontology-map.toml` does not parse. Rename or move the paths named and run it again.

**Vaults from before 30 November 2026 are refused.** Such a vault keeps its prefix map in `.cerbo/ontology-map.json` and names its pages `cerbo://objects/<uuid>`, which this version no longer reads, so a migrated copy would open with its pages unreadable. `cerbo migrate` (with or without `--git`) fails before moving anything or creating a repository, naming what showed the vault's age (the JSON map, the number of pages with old addresses). Import its notes again with `cerbo import-vault` into a new vault. The desktop migration dialog shows the same reason and offers Cancel only.

**Resumable.** Progress is kept in `.cerbo/migrate.toml`. A migration stopped by a crash or power loss is finished by running `cerbo migrate` again: the objects not moved yet are moved, none is lost or duplicated, and the vault ends up as if the migration had run once. An object found both in `.cerbo/objects/` and in `vault/` stops the rerun with an error naming both; they are never merged. Until the migration is finished the folder still counts as an old-layout vault, so nothing opens it half migrated.

In a vault that already has the flat layout (`cerbo.toml` and no `.cerbo/`), the command prints `Nothing to migrate` and changes nothing.

**Git safety commit (`--git`).** With `--git`, the old state is committed before anything moves, and the migration after. When the vault root is not a git repository yet, one is created there (branch `main`, opened at the vault root, never one found above it). The first commit, `Save vault before layout migration`, holds the old layout as it is: everything under `.cerbo/` (but `migrate.toml` and `import-staging/`), even when `.gitignore` ignores it (only `.cerbo/trash/` keeps following the ignore rules), `.gitignore` and `.gitattributes`, with attachments as Git LFS pointers. Then the vault is migrated, `.gitattributes` gets Cerbo's rules (see GIT), and the second commit, `Migrate vault to flat layout`, removes every `.cerbo/` path and adds the flat layout, so `git log --follow` and `git diff -M` show each object file's move from `.cerbo/objects/<uuid>/` to `vault/<uuid>/` as a rename. Both commits carry `Cerbo-Trigger: migrate`. A vault root that already is a repository gets the two commits on its branch (refused on a detached HEAD). The author comes from git config, else from Cerbo's settings (see GIT); with neither, nothing changes. A run that finishes an interrupted migration makes no safety commit, only the migration commit. A migration that fails after the safety commit keeps the repository and that commit. When the migration commit itself fails after the files moved, rerunning `cerbo migrate --git` on the now flat vault makes it: a flat vault whose own repository still has `.cerbo/` paths at its tip gets the migration commit, and otherwise there is nothing to do.

`--git` is refused, with nothing created or moved, when the vault root is inside another git repository (a code project) or holds files that are not vault files (anything but `.cerbo/`, the `cerbo/` symlink tree, `.gitignore`, `.gitattributes` and `.git`): commit your own work first and run `cerbo migrate` without `--git`, or move the vault into a folder of its own.

Usage: `cerbo migrate [PATH] [OPTIONS]`

Arguments:
- `PATH` - The vault folder. Default: the vault found by walking up from the current directory.

Options:
- `--git` - Create a git repository at the vault root when it has none, commit the old layout, migrate, then commit the migration (see **Git safety commit** above)
- `--json` - Output the result as JSON: `{"migrated": true, "path", "id", "objects", "trash", "resumed"}`, with `--git` also `"git": {"branch", "repositoryCreated", "safetyCommit", "migrationCommit"}` (a commit is `null` when none was made), or `{"migrated": false, "path"}` when there was nothing to migrate (with `--git` and only the missing migration commit made, `{"migrated": false, "path", "git"}`)

## vault

Vault management commands for working with multiple workspaces.

Usage: `cerbo vault <SUBCOMMAND>`

### Subcommands:

- `cerbo vault list [--json]` - List all registered vaults, one per line as `<id>: <name>`. Auto-registered vaults are shown with an `(auto)` marker, the active vault with `(current)`, and a vault whose folder no longer exists with `(missing)`. JSON output includes `is_auto` and `missing` boolean fields per vault.
- `cerbo vault add <NAME> <PATH> [--json]` - Register the vault at `PATH` (the directory containing `cerbo.toml`, whose name ends in `.cerbo` unless the vault is inside another repository; see **Vault Folder Names** under STORAGE) under the display name `NAME`, and print its ID. The ID is the one in the vault's `cerbo.toml` (see VAULT IDENTITY). Fails when `PATH` is already registered by hand, when its ID is already registered for another folder (a copy of that vault; the error names both folders and no registry changes), or when `PATH` has the old `.cerbo/` layout (run `cerbo migrate` first)
- `cerbo vault create <NAME> [--path PATH] [--json]` - Create a new vault (the flat layout, as `cerbo init` makes it, with the bundled ontologies) with a new ID and register it under `NAME`, which also heads its README block. It goes into the vault storage, `<storage>/<slug>.cerbo/` (see **Vault Storage** under STORAGE), or into `PATH` when given, which must be missing or empty and end in `.cerbo`. A second vault with the same slug goes into `<slug>-2.cerbo/` (then `-3`, and so on); both are listed under their names. It prints `Created vault in <path>` and `<id>: <name>`; with `--json`, `{"id", "name", "path", "is_auto"}`
- `cerbo vault clone <URL> [PATH] [--name NAME] [--json]` - Add a vault by cloning its git repository (see **git**): `URL` is an `https://` URL, an SSH URL (see **SSH remotes** under **git**) or a local repository path (a URL holding a password or token is refused without being printed back), and `PATH` is a folder that is missing or empty and ends in `.cerbo`; any other `PATH` fails before the remote is contacted and is left unchanged. Without `PATH` the vault goes into the vault storage (see **Vault Storage** under STORAGE): Cerbo clones into a staging folder `<storage>/.clone-<random>/` and, once the checks below pass, renames it to `<storage>/<slug>.cerbo/` (the first free one), where the slug comes from the URL's last path segment without `.git` and `.cerbo` (from `NAME` when given), so `https://forge.example/antono/braindump.cerbo.git` lands in `braindump.cerbo/`; on any failure the staging folder is removed and nothing is left in storage. Cerbo clones into `PATH`, downloads the attachments' Git LFS objects (one that cannot be downloaded stays "not downloaded", with a warning, and the next sync retries it), writes Cerbo's `.gitattributes` rules when the repository lacks them (an uncommitted change), and registers the vault under the ID in its `cerbo.toml` and the name `NAME` (default: the last path segment of `URL` without `.git` and `.cerbo`, so `https://forge.example/antono/braindump.cerbo.git` is registered as `braindump`). A repository whose name does not end in `.cerbo.git` is cloned all the same, into `<slug>.cerbo/`, with `Warning: the repository is not named like a Cerbo vault; rename it to <slug>.cerbo.git ...` on stderr. It prints `Cloned <URL> into <path>` and `<id>: <name>`; with `--json`, `{"outcome": "cloned", "id", "name", "path", "initialised", "not_downloaded": [<paths>], "warning"}` (`"warning"` is `null` for a URL that follows the convention). Credentials for a private repository come as for every git network command (see **Credentials** under **git**) and are stored once the clone worked. An empty repository (just created on the forge) is accepted: a new vault is initialised in `PATH` on branch `main`, tracking `origin`, registered, and left uncommitted (`"initialised": true`; commit it with `cerbo git commit`). It fails, leaves `PATH` as it was before (a folder it created is removed again) and changes no registry, when the repository's root has neither `cerbo.toml` nor `.cerbo/vault.toml` (the error says a vault repository holds only vault data), and when the vault's ID is already registered on this machine (the error names the folder where it is registered). A repository in the old `.cerbo/` layout is kept but not registered: the output gives the command to migrate it, `cerbo migrate --git <path>`, whose migration commit the next sync pushes, then `cerbo vault add`; with `--json`, `{"outcome": "old_layout", "path", "migrate", "warning"}`
- `cerbo vault move <VAULT> [PATH] [--json]` - Move a registered vault's folder, with its git repository, to `PATH` (missing or empty, ending in `.cerbo`; default: `<storage>/<slug of its name>.cerbo/`, see **Vault Storage** under STORAGE), and point the registry entry (manual or auto) at it; the active vault stays active. `VAULT` is a vault ID or name from `cerbo vault list`, or its path; it may also be the path of a vault folder that is not registered because its name lacks `.cerbo`, which is then registered under its folder name at `PATH` (`cerbo vault move ~/notes ~/notes.cerbo` renames it in place); a name that two or more vaults share is refused, changing nothing, with each matching `<id>: <name>  <path>`, so give the ID or path instead. On one filesystem the folder is renamed; across filesystems it is copied into `PATH.cerbo-move/`, synced, renamed to `PATH`, the registry is updated, and only then is the source deleted. The progress is kept in `move.toml` in the config folder, so a move that was interrupted is finished by running the same command again (`"resumed": true`); until then, other vaults cannot be moved, and no vault data exists only in a partial copy. It refuses, changing nothing, when the vault belongs to another repository (a submodule, a repository nested in another, or folders tracked by an outer repository; the error names that repository), when `PATH` exists and is not empty, when a sync waits on conflicts, and when the running daemon cannot close the vault because an agent session or a pending approval uses it. A running daemon is always asked to close the vault first (also with `CERBO_NO_DAEMON`), and serves it again from the new folder afterwards. It prints `Moved <name> from <old> to <new>` and `<id>: <name>`; with `--json`, `{"id", "name", "from", "to", "method": "rename"|"copy", "resumed", "active"}`
- `cerbo vault rename <VAULT> <NAME> [--json]` - Rename a registered vault (`VAULT`: an ID or name from `cerbo vault list`, or its path): its registry name, the heading of its README block, and its folder, which becomes `<new slug>.cerbo` in the same parent folder (in the vault storage, the first free one). The folder is moved as by `cerbo vault move`, so a running daemon closes the vault first and an interrupted rename is finished by `cerbo vault move <VAULT>`. A vault inside another repository (a submodule, a nested repository, or tracked by an outer one), or one whose slug does not change, keeps its folder; only its name and heading change. Outside the vault storage, a folder of the new name that exists already is refused, changing nothing. It prints `Renamed <old> to <new>, folder <from> to <to>` (or `...; its folder stays <path>`) and `<id>: <name>`; with `--json`, `{"id", "name", "previousName", "from", "to"}`
- `cerbo vault path <VAULT> [--json]` - Print the folder of a registered vault (`VAULT`: an ID or name from `cerbo vault list`, or its path), such as `<storage>/braindump.cerbo` for a vault in the vault storage; with `--json`, `{"id", "name", "path"}`. Exits 1 when no registered vault matches, or when two or more vaults share the name (the error lists each matching `<id>: <name>  <path>`; give the ID or path instead)
- `cerbo vault remove <VAULT> [--json]` - Remove a vault from the registry (manual or auto); `VAULT` is a vault ID or name from `cerbo vault list`, or its path (a name two vaults share is refused; give the ID). It prints `Removed <id>: <name> from the list; its files are kept in <path>`: the vault's files are left alone. When the active vault is removed, the first vault left becomes active
- `cerbo vault remove --missing [--json]` - Remove every registered vault whose folder no longer exists (a deleted or cleaned-up folder; `cerbo vault list` marks them `(missing)`), printing `Removed <id>: <name>  <path>` for each, or `No vault is missing its folder`; with `--json`, `{"removed": [{"id", "name", "path", "is_auto"}]}`
- `cerbo vault active <ID> [--json]` - Set the active vault, used when no vault is found around the current directory (see VAULT AUTO-DISCOVERY). An auto-registered vault is refused (`vault not found`): register it with `cerbo vault approve` first
- `cerbo vault approve <ID> [--json]` - Promote an auto-registered vault to the manual registry. Moves the entry from `vaults.auto.toml` to `vaults.toml`. Errors if the ID is not in the auto registry or the path is already manually registered.
- `cerbo vault agent <VAULT> host [on|off] [--json]` and `cerbo vault agent <VAULT> host-path add|remove <PATH> [--write] [--json]` - Show or set host access, the files an agent may reach outside the vault (see HOST ACCESS in AGENT PERMISSIONS). Without `on` or `off`, `host` prints `on` or `off` and the allowed paths, one per line as `read` or `write`, a tab and the path; with `--json`, `{"vault": <id>, "name": ..., "host": {"enabled": bool, "paths": [{"path": ..., "write": bool}]}}`. `host-path add` resolves the path (it must exist), refuses places that are never reachable and warns about an entry that covers your whole home folder; adding a path again changes its mode; `--write` lets agents write there, not only read. Like the level, these are stored in `agents.toml`, take effect on the agent's next call, and cannot be read or changed by an agent.
- `cerbo vault agent <VAULT> [read|auto|approve] [--json]` - Show or set what agents may do in a vault (see AGENT PERMISSIONS). `VAULT` is a vault ID or name from `cerbo vault list`, or its path. With a level, it is stored and takes effect at once, also for agents that are connected; without one, the current level is printed (`read` for a vault never configured). With `--json`, `{"vault": <id>, "name": ..., "agent": <level>}`. Only you can set the level: no agent tool reads or changes it. The command reads and writes `agents.toml` directly and never contacts the daemon (so it works while the daemon is starting, as in the Home Manager service's `ExecStartPre`, and is unaffected by `CERBO_NO_DAEMON`). Exit status: 2 when `VAULT` is not registered (the registry was read and has no such vault); 1 on any other failure, including a `vaults.toml` that cannot be read or parsed.

## git

Keep the vault in git. One vault is one repository, rooted at the vault folder (the one holding `cerbo.toml`) and holding only vault data: `cerbo.toml`, `vault/`, `trash/`, `README.md`, `AGENTS.md`, `.gitignore`, `.gitattributes` and `mcp.toml` (the vault's MCP server switches for agents). Any other file in the folder is listed as not vault data and is never committed, and never blocks a git command. Git runs inside `cerbo` itself (libgit2); no `git` program is needed. Remotes are HTTPS or SSH (see **SSH remotes** below).

Cerbo opens the repository at the vault folder only, never one found further up. A vault in a code project works as a submodule of the project or as a repository of its own that the project ignores; Cerbo never stages, commits or changes anything in the project's repository, including the submodule pointer, which stays yours to commit. A vault whose files are tracked directly by a repository around it is not git-backed: git commands fail with an error explaining the one-vault-one-repository rule (remove the vault from that repository, or make it a submodule).

When a submodule update has left the vault's HEAD detached at the tip of its branch (or behind it), opening the vault checks out the branch at that commit; a HEAD detached at a commit that is not on the branch is left alone, and commits are refused with an error saying the vault is not on its branch.

Usage: `cerbo git [--vault VAULT] <SUBCOMMAND>`

`VAULT` is a registered vault's ID or the vault folder; by default the vault is found from the current directory (see VAULT AUTO-DISCOVERY).

### Subcommands:

- `cerbo git init [--remote URL] [--json]` - Make the vault a git repository on branch `main`, with `origin` set to `URL` when given (nothing is pushed). It makes sure `.gitignore` holds `/cerbo/` and `.gitattributes` holds Cerbo's rules (attachments in Git LFS, `meta.ttl` and `annotations.ttl` merged with `merge=cerbo-ttl`; existing lines are kept and the section is appended once), then commits the vault data as the first commit (`Cerbo-Trigger: init`). Attachments are committed as Git LFS pointers, their bytes kept in the repository's local LFS store (`lfs/objects/` in its git directory), so `git` with `git lfs` reads them as usual. Only vault data goes into the commit: a file you staged yourself with `git add` that is not vault data is left out and stays staged. The author is `user.name` and `user.email` from your git config, else from Cerbo's settings (see `cerbo git commit`); without either it fails, saying how to set one, and changes nothing. It prints the branch and the commit, and one `Not vault data, not committed: <path>` line per other file; with `--json`, `{"branch", "commit", "remote", "gitattributes_written", "other_files": [{"path"}]}`. It fails and changes nothing when the vault is already a git repository, when a repository around the vault tracks its files, or when `URL` holds a password or token, or an `https://` URL holds a user name (for example `https://TOKEN@host/...`; the URL is never printed back). An SSH URL names its user (`git@host:owner/repo.git`) and is taken as given. When `VAULT` is a registered vault whose folder is an empty, uninitialised submodule of a project (cloned without `--recursive`), it fetches only that submodule instead and checks out its branch; `--json` prints `{"submodule_fetched": true, "path"}`. Other commands on such a vault fail saying its data is not fetched.
- `cerbo git remote [URL] [--json]` - Without `URL`, print the URL of `origin` (without any user name, password or token in it), or `none` when the vault has no `origin`; with `--json`, `{"remote": <url or null>}`. With `URL`, set `origin` to it: it is added when the vault has none, and replaced when it points elsewhere, in which case the remote-tracking refs of the old remote (`refs/remotes/origin/*`) are removed and the next fetch fills them from the new one. The same URL as now changes nothing. Nothing is fetched or pushed: run `cerbo git sync` next. It prints `Remote origin: <url>; nothing was pushed (cerbo git sync)`, or `Remote origin is already <url>; nothing changed`; with `--json`, `{"remote", "changed"}`. For a vault that is a submodule of a project, only the vault's own `origin` changes, never the project's `.gitmodules`, and it says so. When the daemon runs, the change goes through it, after the writes queued before it. It fails and changes nothing when `URL` holds a password or token, or an `https://` URL holds a user name (the same error as `cerbo git init --remote`; the URL is never printed back), when the vault is not git-backed (enable git first with `cerbo git init`), and while a sync is stopped on conflicts (resolve or abort it first). The desktop app's Vault info dialog offers the same as Enable git, Add remote and Change, and syncs right after a remote is set.
- `cerbo git status [--json]` - Show the uncommitted changes in vault terms, not as raw paths. Each changed object is one line, `<kind> "<title>" <uuid>: <changes>`, where kind is `page`, `attachment`, `view`, `ontology`, `database`, `canvas` or `memory`, and changes are, in this order, `created`, `edited` (its text, a view, an attachment's bytes or other metadata), `renamed` (followed by `(was "<old title>")`), `moved` (to another folder), `retyped` (an `rdf:type` added or removed), `annotated` (the triples of `annotations.ttl` changed), `trashed` (moved from `vault/` to `trash/`), `restored` (back from the trash) and `deleted` (emptied from the trash, or its folder removed). Changes come from comparing the object's files with the last commit, `meta.ttl` triple by triple, so a page moved to the trash is one `trashed` object, not a deletion and a creation. The title is the current one, or the last committed one for a trashed or deleted object. Changed vault files outside objects (`cerbo.toml`, `README.md`, `AGENTS.md`, `.gitignore`, `.gitattributes`, `mcp.toml`) are listed as `file <path>: created|edited|deleted`. Attachments are compared with their Git LFS pointer, so an attachment whose bytes did not change is not listed. Then, under `Not vault data, never committed:`, the other files in the folder (a folder ends with `/`); they never count as changes. With nothing to commit it prints `Nothing to commit`. With `--json`, `{"clean": <bool>, "remote": <url or null>, "objects": [{"uuid", "kind", "title", "changes": [...], "previous_title"}], "files": [{"path", "change"}], "other_files": [{"path"}]}`, where `previous_title` is there only for a renamed object. Before the changes it prints `Remote: <url>` when the vault has an `origin`; the URL is shown without any user name, password or token in it. It reads only: nothing is staged or written. It fails, saying to run `cerbo git init`, on a vault that is not git-backed.
- `cerbo git commit [-m BODY] [--json]` - Commit every uncommitted change to vault data in one commit, with the message format of COMMIT MESSAGES: Cerbo builds the subject and the trailers (`Cerbo-Trigger: user`) from the changes `cerbo git status` shows; `BODY` (`-m`, `--message`) goes between them, wrapped at 72 characters, with any line starting with `Cerbo-` or `Co-authored-by:` removed. Files that are not vault data are left out and never block the commit. An object an agent wrote to since the last commit gets `by <agent>` in its `Cerbo-Object` trailer and the agent a `Co-authored-by` trailer: the daemon notes every agent write in a git-backed vault in its agent journal, `<cache>/<vault-id>/git-journal.toml` (per machine, never committed; it survives a restart of the daemon), and a commit removes the objects it committed from it. When the daemon runs, the commit goes through it, after the writes queued before it. The author and committer are `user.name` and `user.email` from your git config (the repository's, global or system), else `name` and `email` under `[user]` in `git.toml` in Cerbo's config folder (`~/.config/cerbo/git.toml`); without either the command fails, saying how to set one, and commits nothing. It prints `Committed <commit> on <branch>: <subject>` and one `Not vault data, not committed: <path>` line per other file; with `--json`, `{"committed": true, "commit", "branch", "subject", "message", "objects", "files", "other_files"}`. With nothing to commit it makes no commit, prints `Nothing to commit` (`{"committed": false, "other_files"}`) and exits with status 0. It fails on a vault that is not git-backed, and on a detached HEAD that is not on the vault's branch.
- `cerbo git log [--object UUID] [--limit N] [--json]` - Show the vault's history, newest first, at most `N` commits (default 20): per commit its short id, date (UTC), author, subject and body, then the objects its `Cerbo-Object` trailers name, as `<kind> "<title>" <uuid>: <changes>` with `(was "<old title>")` for a rename and `by <agents>`, and its `Cerbo-File` trailers as `file <path>: <change>`. With `--object`, only the commits that changed that object: those whose `Cerbo-Object` or `Cerbo-Resolved` trailers name it, and commits made outside Cerbo (without `Cerbo-Format`) that changed a file in its folder. With `--json`, a list of `{"commit", "parents", "author", "email", "time" (Unix seconds), "date" (RFC 3339), "subject", "body", "trailers": {"format", "trigger", "objects": [{"kind", "uuid", "changes", "title", "previous_title", "agents"}], "files": [{"path", "change"}], "resolved": [{"uuid", "kind", "outcome", "by"}], "co_authors"}}`; absent values are left out. It reads only.
- `cerbo git sync [--json]` - Sync with `origin`: fetch, merge `origin/<branch>` into the local branch, push. It refuses to start while `cerbo git status` shows uncommitted changes (commit them first with `cerbo git commit`); nothing is fetched or merged then. When the local branch has no commit the remote lacks, it fast-forwards and pushes nothing. When both sides have new commits it merges them: `meta.ttl` and `annotations.ttl` changed on both sides are merged as sets of triples (a triple added or removed on one side is applied, `schema:dateModified` takes the later value, other single-valued properties such as the title changed differently on both sides are a conflict; the file stays valid Turtle and is written in Cerbo's normal form), and a clean merge becomes a merge commit with the subject `Merge <N> remote commits into <branch>` and `Cerbo-Trigger: sync` (see COMMIT MESSAGES), then is pushed. When the remote rejects the push because it moved on, sync fetches and merges once more; a second rejection stops with an error and keeps the local commits, merge commits included. Sync never force-pushes and never rewrites commits the remote has. Attachments the merge brings are downloaded from Git LFS; one that cannot be downloaded keeps its pointer and the next sync retries it. It prints what happened (`Fast-forwarded`, `Merged N remote commit(s)`, `Pushed`, or that the branch has every remote commit); with `--json`, `{"status": "merged", "branch", "outcome": "up_to_date"|"fast_forward"|"merged", "head", "remote_commits", "merge_commit", "needs_push", "pushed": {"branch", "commit", "lfs_objects"}, "retried", "not_downloaded"}` (absent values left out). **Conflicts:** when the merge leaves conflicts, sync stops before committing or pushing, lists each conflicted object with its title and kind - `text` (both sides changed the same lines of the page; `page.md` then holds conflict markers), `title`, `property` (another single-valued property), `deleted` (trashed or deleted on one side, edited on the other; the vault keeps this machine's side meanwhile) - and exits with status 1; with `--json`, `{"status": "conflicts", "branch", "remote_commits", "conflicts": [{"object", "kind", "title", "deleted_on", "properties", "paths", "resolved", "resolved_by"}]}`. The sync state, with the head before sync started, is kept in `cerbo-sync.toml` in the repository's git directory, so a stopped sync survives a restart: `cerbo git sync` again lists the open conflicts, and once none is open makes the merge commit (with one `Cerbo-Resolved` trailer per conflict) and pushes. A page written while the sync waits stays uncommitted: the merge commit holds only the merge and the resolutions. `cerbo git commit` is refused meanwhile. **Safety:** sync refuses, before changing anything, a remote commit holding a path it must not write (one naming the git directory, such as `.git/config`, or leaving the vault root, such as `../x`), and a merge or fast-forward that would overwrite or remove a local file that is not vault data and is not committed (it names the files; move them away and sync again). The sync state is written before any file changes, so when a merge or fast-forward fails half-way (a disk full, a folder that cannot be written) `cerbo git sync`, `resolve` and `commit` are refused and `cerbo git abort` restores the vault. Credentials are asked for as described under Credentials. When the daemon runs, the merge goes through it, after the writes queued before it; a page write requested during the merge waits until it ends and is not part of the merge commit.
- `cerbo git resolve <UUID> ours|theirs [--kind KIND] [--json]`, `cerbo git resolve <UUID> --content FILE [--json]` - Resolve the open conflicts of the object `UUID` (or of a vault file outside the objects, by its path) in a sync that stopped on conflicts: `ours` keeps this machine's side, `theirs` takes the remote's, `--content FILE` gives the page's new text (a text conflict only, never an attachment, which takes one side; `-` reads standard input). For a `deleted` conflict, the side that trashed the object trashes it and the other side keeps the edited page; the conflict list says which is which. With `--kind text|title|property|deleted`, only that conflict of the object. The resolution is recorded as `Cerbo-Resolved: <uuid> <kind> ours|theirs|edited by user` in the merge commit. When it resolves the last open conflict, the sync goes on: the merge commit is made and pushed, as `cerbo git sync` does. It prints the resolved and the remaining conflicts; with `--json`, `{"resolved": [...], "remaining": [...], "sync": {...}}` (`sync` only when the sync went on). It fails when no sync waits on conflicts, or when the object has no open conflict (of that kind).
- `cerbo git abort [--json]` - Abort a sync that stopped on conflicts, or one that failed half-way while it updated the files: the working tree, the index and the local branch go back to exactly how they were before sync started (a merge commit an earlier attempt of that sync made and could not push is dropped; a commit anyone else made after the sync started is never dropped: the branch then goes back to it instead), and `cerbo-sync.toml` is removed. It prints `Aborted the sync: <branch> is back at <commit>`; with `--json`, `{"branch", "head"}`. It fails when no sync waits on conflicts.
- `cerbo git merge-ttl <BASE> <OURS> <THEIRS>` - Merge three versions of a Cerbo Turtle file as sets of triples, as sync does, and write the result to `OURS`: a merge driver for people using the `git` program on a vault repository, whose `.gitattributes` marks `meta.ttl` and `annotations.ttl` with `merge=cerbo-ttl`. Register it with `git config merge.cerbo-ttl.driver "cerbo git merge-ttl %O %A %B"`; without a driver git falls back to a text merge. It exits with status 0 for a clean merge, 1 when single-valued properties conflict (`OURS` then holds this side's values and the conflicts are printed to standard error), and 2 when a file cannot be read or is not valid Turtle (`OURS` is left as it was). It works on no vault.
- `cerbo git logout <HOST> [--json]` - Forget the user name and token stored for `HOST` (like `forge.example`, `forge.example:8443`, or a remote's `https://` URL, which names its host); the next push or fetch to that host asks for credentials again. It prints `Forgot the stored credentials for https://<host>`, or `No credentials are stored for https://<host>` (still exit status 0); with `--json`, `{"host", "removed"}`. It works on no vault: credentials belong to the host, shared by every vault with a remote there. `HOST` is never printed back when it is not a host name (it may hold a pasted token).

### Credentials

Cerbo signs in to an HTTPS remote with HTTP basic auth: the account's user name and a personal access token as the password, for git and for Git LFS alike (Forgejo, Gitea, GitHub, GitLab). The token needs read access to the repository to fetch and clone, and write access to push (on Forgejo and Gitea: `read:repository` and `write:repository`). A public repository needs none.

Credentials come from, in this order: `CERBO_GIT_USERNAME` and `CERBO_GIT_TOKEN` when both are set (Cerbo then never asks, and does not store them); credentials already given in this run; the system credential store (Secret Service on Linux, Keychain on macOS, Credential Manager on Windows, Keystore-backed storage on Android), with one entry per remote host, keyed `https://<host>` (service `cerbo-git`). When the remote refuses or wants credentials, Cerbo asks on the terminal (when the command runs in one): the user name, then the token with echo off. They are stored only after the operation succeeded with them; a token the remote refuses fails the command with an authentication error that says the access the token needs, and nothing is stored. Without a terminal and without the environment variables the command fails, saying how to give them. When no credential store is available (a headless machine without Secret Service), the credentials serve the current command only, and Cerbo says that they will not be remembered.

**SSH remotes.** An SSH URL, `user@host:owner/repo.git` or `ssh://[user@]host[:port]/owner/repo.git` (`git+ssh://` too), is used over SSH; an `https://` URL over HTTPS. Without a user, `git` is used. Cerbo signs in with a key: first the keys of your ssh-agent (`SSH_AUTH_SOCK`), then the files `id_ed25519`, `id_ecdsa` and `id_rsa` in `~/.ssh`, in that order. It does not read `~/.ssh/config` (`Host` aliases, `IdentityFile`, `ProxyJump`): a URL names the real host and port. When the only key that could work is encrypted, Cerbo asks for its passphrase on the terminal (echo off), or takes it from `CERBO_SSH_PASSPHRASE`; a passphrase that worked is kept in memory until the process ends, never on disk. Loading the key into ssh-agent avoids the question. The host key is checked against `~/.ssh/known_hosts` (plain and hashed entries, `[host]:port`, wildcards, `@revoked`). An unknown host is asked about on the terminal, showing its `SHA256:` fingerprint; only `yes` trusts it, and the key is added to `known_hosts`. A host whose key changed is refused, never asked about; fix `known_hosts` yourself once you know why. Without a terminal an unknown host or an encrypted key fails the command, saying what to do. The daemon's background fetch never asks: until the host is in `known_hosts` (trusted from the CLI or the app) and, for an encrypted key not in ssh-agent, a sync in the desktop app has given the passphrase (the daemon then keeps it in memory; one typed for the CLI stays in that command's process), its fetch fails and is only logged. Attachments (Git LFS) over SSH get their LFS address and token from the server's `git-lfs-authenticate`; a server without it is reached at the same host and path over HTTPS, with the stored credentials. SSH remotes work in the CLI and the desktop app; the Android app takes only HTTPS remotes. The desktop app's remote URL fields have an HTTPS / SSH switch that follows a pasted URL and rewrites it when flipped, and they ask for a passphrase or about a new host in a dialog.

Tokens are never written to the vault, to `.git/config`, to the remote URL, to Cerbo's settings or logs, and are never shown in errors; a remote URL holding `user:token@` is refused by `cerbo git init` and shown without it everywhere else. Credentials go only to the remote's own host over HTTPS (plain HTTP only to this machine), never to another host an LFS server points at. Agents never see them: git network operations run in Cerbo's own process.

### Background fetch

While the daemon serves a git-backed vault that has an `origin`, it fetches `origin` when it starts serving the vault and then every 15 minutes. Set the interval per vault in its `cerbo.toml`:

```toml
[git]
fetch_interval_minutes = 15   # 0 turns background fetch off
```

A fetch only updates the remote-tracking branches (`refs/remotes/origin/*`): no vault file, no local branch and no index entry changes, no tag is fetched and `FETCH_HEAD` is not written; bringing the remote's commits into the vault is a sync, which runs only on request. The daemon fetches with the stored credentials of the remote's host (or `CERBO_GIT_USERNAME` and `CERBO_GIT_TOKEN`) and never asks for any; a fetch that fails (the remote cannot be reached, credentials are missing) is only logged. When the remote branch then has commits the local branch lacks, the daemon sends a `remote_ahead` event carrying the number of commits and their subjects to the clients that show remote changes to a person (they subscribe with `remote_changes`; never agents), once per new remote head: a head counts as announced only once such a client was told, so while none is connected it is sent again at each fetch. The last announced head and the time of the last successful fetch are kept per vault in `state.toml` in Cerbo's cache folder, whose updates are serialised with the lock file `state.toml.lock` beside it.

## page

Page management commands for creating, reading, and modifying wiki pages.

Usage: `cerbo page <SUBCOMMAND>`

### Subcommands:

- `cerbo page list [--json] [--vault <ID>]` - List all pages in the current vault (auto-discovered from CWD, or override with --vault): a header line naming the vault, then one `<uuid>: <title>` per page, followed by ` [<virtual path>]` for a page inside a folder. With `--json`, a JSON array of objects with `uuid`, `title` and `virtualPath` (a string, or `null` at the root).
- `cerbo page create <TITLE> [--json]` - Create a new page with the given title and print its UUID (`Created page with UUID: <uuid>`; with `--json`, `{"uuid": ...}`)
- `cerbo page read <UUID> [--json]` - Print the markdown content of a page (with `--json`, `{"content": ...}`)
- `cerbo page write <UUID> <CONTENT> [--json]` - Replace the whole content of a page with `CONTENT`; its links and annotations are re-extracted, and a link to a missing object is reported on stderr while the save still succeeds
- `cerbo page delete <UUID> [--json]` - Delete a page by its UUID (moved to the trash, see below)
- `cerbo page move <UUID> <PATH> [--json]` / `cerbo page move <UUID> --root [--json]` - Set the page's virtual path (its folder in the symlink tree and in the desktop sidebar) to `PATH`, or clear it with `--root`. Exactly one of `PATH` and `--root` is required. `PATH` is segments joined by `/` with no leading or trailing slash, no empty segment and no `.` or `..` segment; an invalid path exits non-zero with the broken rule on stderr and writes nothing. Only the page's own `meta.ttl` changes; slug, title and content stay. Prints `Moved <uuid> to <path>` (or `to root`); with `--json`, `{"uuid": ..., "virtualPath": <string or null>}`.
- `cerbo page backlinks <UUID> [--json] [--vault <ID>]` - List the pages that link to an object and the views that list it as an object node, one per line as `<uuid>: <title>` (a view ends in ` (view)`), ordered by title then UUID. A view's query nodes and the default view "All notes" do not count. With `--json`, stdout is only a JSON array of objects with `uuid`, `title` and `objectType` (`View` for a view, else the object's type such as `Note`). An unknown UUID exits non-zero with "Object not found".

**Backlinks come from the semantic index.** A page's links are stored only in its own `page.md`; saving a page never writes to the objects it links to. Cerbo keeps a per-machine index of every page's links in the user cache (`$XDG_CACHE_HOME/cerbo/index/`, never inside the vault; see SEMANTIC INDEX) and answers `cerbo page backlinks` from it. Before answering, the index picks up pages that were added, edited or deleted outside Cerbo (by git, file sync or an editor), so a synced page that links here is listed without running `cerbo index`. The first command that needs the index builds it, with progress on stderr. While another Cerbo process (such as the desktop app) is using the index, the command waits up to 5 seconds and then fails with "index busy". Deleting the index directory loses nothing; it is rebuilt from the vault files.

**Delete moves the page to the trash.** `cerbo page delete` renames the object's directory from `vault/<uuid>/` to `trash/<timestamp>-<uuid>/` rather than removing it. Every file inside is preserved byte-for-byte, so a mistaken delete is recovered by moving the directory back to `vault/<uuid>/` (or with `page_restore`). The trash is vault data: it is not git-ignored, so a page trashed on one machine arrives trashed on another. Deleting, recreating and deleting the same UUID again leaves two separate entries; neither overwrites the other.

Trashed objects are outside the live set: they do not appear in `cerbo page list`, do not resolve, are not indexed, and get no symlink. A page that still links to a trashed object reports a broken link — the object is never resurrected.

Nothing prunes the trash. Remove entries yourself when you are sure: with **Empty trash** in the desktop app's trash view (the Trash button in the toolbar), or with `rm -rf trash/<entry>`. Agents cannot empty it.

## folder

Operate on the folders of the virtual tree. A folder exists while at least one page's `cerbo:virtualPath` is that path or lies under it, or while it is pinned (created with `folder create`); an unpinned folder disappears when the last page moves out.

The vault's sidebar layout lives in the "All notes" default view object (see `view`), `vault/<uuid>/view.toml`, where `<uuid>` is derived from the vault id, so every clone uses the same object and the layout is committed and synced like any other object. The file holds `all_pages = true` (every page is shown, by its path; the layout never hides one), `pinned`, the folders that exist with no page in them, and `order`, a table mapping a folder path (`""` is the root) to its children in display order, where a page is its UUID and a child folder is its name followed by `/`. Children named there come first, in that order; the others follow with folders before pages, each by name or title: letter case is ignored and digits count as a number, so `Page 2` comes before `Page 10`. Entries that name nothing are skipped. The object is written on the first layout change (`folder create`, `folder order`, `folder delete`, or a `folder rename` that touches the layout), never on a read; until then the tree has the default order. A file that does not parse is reported, naming it, and never overwritten. The desktop app reads the same file. In git the layout shows as `view <uuid> created "All notes"` (later `edited`). A `tree.toml` at the vault root, written by earlier builds, is moved into the object the next time the vault is opened (by the desktop app, `cerboid` or any `cerbo` command) and then removed; when the object already exists the file is left unchanged with a warning naming it, and a file that does not parse is not moved.

Usage: `cerbo folder <SUBCOMMAND>`

### Subcommands:

- `cerbo folder list [--json]` - Print the tree in its stored order, two spaces of indent per level: a folder as `name/`, a page as `Title  <uuid>` (two spaces before the UUID), any other object but a view (an attachment, a database) as `Title [Type]  <uuid>`. With `--json`, nested nodes `{"kind": "folder", "name", "path", "pinned", "children"}`, `{"kind": "page", "uuid", "title"}` and `{"kind": "object", "uuid", "title", "objectType"}`.
- `cerbo folder create <PATH> [--json]` - Create an empty folder by pinning `PATH` in the default view's `view.toml`; it stays in the tree until deleted, with or without pages. A folder that already exists (pinned, or from page paths) is refused with `folder already exists: <path>`. Prints `Created folder <path>`; with `--json`, `{"path": ...}`.
- `cerbo folder delete <PATH> [--json]` - Delete an empty folder: unpin it and everything under it and drop its order lists and its place in the parent's order. A folder with any object under it (a page, an attachment, a database; views have no folder) is refused with `folder is not empty: <path> (<n> objects)`; move or delete them first. Prints `Deleted folder <path>`; with `--json`, `{"path": ...}`.
- `cerbo folder order <FOLDER> <ENTRY>... [--json]` / `cerbo folder order --root <ENTRY>... [--json]` - Set the display order of a folder's children (or the root's). An `ENTRY` is a page UUID or a child folder name, with or without a trailing `/`. Children left out follow in the default order; entries naming no child of that folder are dropped, and a malformed entry fails before anything is written. Prints `Ordered <folder|root> (<n> entries)`; with `--json`, `{"folder": <path, "" for the root>, "entries": [...]}` as stored.
- `cerbo folder rename <OLD> <NEW> [--json]` - Replace the folder prefix `OLD` with `NEW` on every page whose virtual path is `OLD` or starts with `OLD/`; nested folders move along (`notes/rust` becomes `archive/rust` when `notes` is renamed to `archive`), and `notebook` is not under `notes`. Both paths must be non-empty and valid; that is checked before any page is written. Renaming onto an existing folder merges the two. Each page's `meta.ttl` is written on its own; a page that cannot be written is reported on stderr as `Error: could not move <uuid>: <reason>`, the others are still moved, and the command exits non-zero. Prints `Renamed <old> to <new> (<n> pages)`; with `--json`, `{"from": ..., "to": ..., "pages": <n>, "failed": [<uuid>, ...]}`. With no page under `OLD` it exits zero with `0 pages`. The layout follows: pinned folders and order lists at or under `OLD` move to `NEW`, the folder keeps its place in its parent's order when the parent stays the same, and a pinned folder with no pages is renamed too.

A slug collision inside the target folder (two pages that would share `<folder>/<slug>.md`) is not refused by `page move` or `folder rename`; `cerbo index` reports it and `cerbo symlink` refuses to build until it is resolved.

## view

Operate on views: alternative sidebar trees over the same objects. A view is an object of type `View` (`schema:ItemList`) stored in `vault/<uuid>/`: `meta.ttl` holds its title and one `schema:hasPart` per object it references, and `view.toml` holds the tree. A view never moves or copies an object and is not itself a page. The default view "All notes" is a view object too, with a uuid derived from the vault id (the same on every clone): it shows every object but views by its path, and its `view.toml` holds the folder layout (see `folder`) instead of nodes. It is written on the first folder change; until then it is listed all the same. It cannot be deleted, and `view set` refuses it with `the default view has no nodes`.

A tree is a JSON array of nodes: `{"kind": "folder", "name": "...", "children": [...]}`, `{"kind": "object", "uuid": "..."}` (any object of the vault, notes, canvases, databases, attachments, ontologies and memories alike; the older `"page"` kind is still accepted) and `{"kind": "query", "name": "...", "sparql": "SELECT ?page WHERE {...}"}`. The same object may appear any number of times. An object node must name an existing object and a query must run, or nothing is written. A `view.toml` that does not parse is reported and never overwritten.

Usage: `cerbo view [--vault <ID>] <SUBCOMMAND>`

### Subcommands:

- `cerbo view list [--json]` - Print the views, one `Title  <uuid>` per line: "All notes" first, then the others by title. With `--json`, a JSON array of objects with `uuid`, `title` and `default` (true for "All notes" only).
- `cerbo view show <UUID> [--json]` - Print the view's tree with objects looked up and queries run (for "All notes", every object but views by folder, as `folder list` orders it), two spaces of indent per level: a folder as `name/`, a page as `Title  <uuid>`, another object as `Title [Type]  <uuid>`, a deleted object as `(missing page)  <uuid>`, a query as `? name`. A query shows at most 137 pages and its own error if it fails. With `--json`, the resolved tree.
- `cerbo view create <TITLE> [--tree FILE] [--json]` - Create a view. `--tree` is a file with the JSON array of nodes, or `-` for standard input; without it the view is empty. Prints the new UUID; with `--json`, an object with `uuid`.
- `cerbo view set <UUID> [--title TITLE] [--tree FILE] [--json]` - Replace the whole tree (`--tree`) and/or rename the view (`--title`); one of the two is required.
- `cerbo view delete <UUID> [--json]` - Move the view to the trash. Its objects are not touched. "All notes" is refused with `the default view cannot be deleted`.

When a daemon serves the vault, the changes go through it like other writes.

## resolve

Resolve a UUID to its local filesystem path.

Usage: `cerbo resolve <UUID> [--json]`

Arguments:
- `UUID` - The UUID of the object to resolve

Options:
- `--json` - Output result as JSON with path field

## info

Show configuration and vault information.

Usage: `cerbo info [--json]`

Options:
- `--json` - Output result as JSON with config_dir, cache_dir, and vaults

## import-ontology

Import an ontology file and create an Ontology object (`rdf:type schema:DefinedTermSet`). The file is read as RDF, whatever its format (Turtle, N-Triples, N-Quads, TriG, RDF/XML or JSON-LD, chosen by the file's extension and content), and stored as Turtle in the object's `ontology.ttl`; the object has no `page.md`. A file that is not RDF, or holds no triples (an HTML page, an error page), is refused: nothing is created and the prefix map does not change. The object is titled with the ontology's own title when it has one.

With `--prefix` and `--namespace`, the vault's `cerbo.toml` then maps the prefix (in `[prefixes.<prefix>]`) to the namespace IRI and the new object's UUID, so `[Text]{prefix:Type}` annotations resolve to `<namespace>Type`. The two flags must be given together; with only one of them the command fails and creates nothing. Without them the object is created, the map is not changed, and a warning says that annotations cannot use the ontology until it is registered.

The built-in prefixes (`schema`, `foaf`, `dcterms`, `skos`, `rdf`, `rdfs`, `owl`, `xsd`) resolve without any registration; register one only to bind it to a different namespace.

Usage: `cerbo import-ontology <URL> [--prefix <PREFIX> --namespace <IRI>] [--json]`

Arguments:
- `URL` - The URL of the ontology file (e.g., Schema.org or FOAF)

Options:
- `--prefix <PREFIX>` - Annotation prefix to register (requires `--namespace`)
- `--namespace <IRI>` - Namespace IRI the prefix expands to, e.g. `https://example.org/vocab#` (requires `--prefix`)
- `--json` - Output result as JSON with uuid, url, prefix and namespace fields

## import-vault

Import an Obsidian or Tolaria vault (a folder of Markdown notes with YAML frontmatter and `[[wikilinks]]`) into a Cerbo vault. Every note becomes a page, links become `cerbo:///<uuid>` links, referenced files become Attachment objects, frontmatter becomes RDF in `meta.ttl`, and Obsidian `.canvas` boards become Canvas objects. The source folder is only read: no file under it is created, changed, moved or deleted.

Usage: `cerbo import-vault <DIR> [--from obsidian|tolaria] [--vault <ID> | --new <PATH> [--name <NAME>]] [--force] [--dry-run] [--json]`

Arguments:
- `DIR` - The folder to import (the Obsidian or Tolaria vault)

Options:
- `--from <FORMAT>` - Source format, `obsidian` or `tolaria`; overrides detection
- `--vault <ID>` - Import into this registered vault (an ID from `cerbo vault list`). An unknown ID fails with "Vault not found" and writes nothing.
- `--new <PATH>` - Create a vault in `PATH` (missing, or empty but for `.git`, and ending in `.cerbo`), initialise it as `cerbo init` does, register it, and import into it. A folder holding other files is refused. The vault is created only after the source has been read and planned, so a source that cannot be imported leaves no empty vault behind.
- `--name <NAME>` - Name of the vault created by `--new` (default: the source folder name). Needs `--new`.
- `--force` - Import a folder that was already imported into this vault: makes a second, separate copy with its own ontology and prefix
- `--dry-run` - Read the source and print the report without asking for a vault or writing anything (no vault, no registry file)
- `--json` - Print only the report, as one JSON object (see below). An error prints `{"error": true, "message": ...}`.

`--vault` and `--new` cannot be combined: that is a usage error (exit status 2).

**Target vault:** without `--vault` or `--new`, on a terminal, the command lists the registered vaults by number (name and path) plus "Create a new vault" on stderr and reads the answer from stdin; "Create a new vault" then asks for a folder (`~/` is expanded) and a name. When stdin is not a terminal the command fails with "no target vault: pass --vault <ID> or --new <PATH>" and writes nothing.

**Format detection:** a folder with `.obsidian/` is Obsidian. A folder without it that has a `views/` folder of `.yml` files, or a Markdown note with a `type:` frontmatter field, is Tolaria. Anything else fails with "cannot detect vault format, pass --from obsidian|tolaria". A Cerbo vault (a folder holding `cerbo.toml`, or the old `.cerbo/`) is refused, also with `--from`. The report says which format was used and why.

**Mapping:**
- Note (`*.md`) - a page (`rdf:type schema:NoteDigitalDocument`); `page.md` holds the body without its frontmatter
- Title - Tolaria: the first H1, else the file stem; Obsidian: the file stem. `# <title>` is prepended when the body does not start with it.
- Folder - `cerbo:virtualPath` (the page's folder in the sidebar and symlink tree)
- File stem - `cerbo:slug`, transliterated to ASCII; a second note in one folder with the same slug gets `-2`, then `-3`, and is listed under renamed slugs
- File times - `schema:dateCreated` (birth time, else modification time) and `schema:dateModified`
- `[[Note]]`, `[[Note|text]]`, `[[Note#Heading]]`, `![[Note]]` - `[text](cerbo:///<uuid>)`, where text is the `|text` part, else the target's title; the `#Heading` is dropped and counted. A target matches a note by relative path, then file stem, then title, then Obsidian alias, ignoring case; with several matches the one nearest the linking note's folder wins and the link is listed as ambiguous.
- `[text](other.md)`, `[text](../other%20note.md)` - `[text](cerbo:///<uuid>)`; external URLs are left alone
- `![[photo.png]]`, `![alt](path)`, `[text](path)` to a local file - one Attachment object per file, however many notes use it, linked as `![alt](cerbo:///<uuid>)` or `[text](cerbo:///<uuid>)`. Files are matched by relative path, then by file name anywhere in the vault. Files no note references are imported as attachments too and listed in the report as unreferenced.
- Links inside code blocks and inline code - left unchanged
- Unresolved links - kept as written and listed in the report
- Frontmatter `type: X` (Tolaria) - a second `rdf:type <ns>X`; a note with `type: Type` declares the class `X` in the import's ontology, labelled with its title
- Frontmatter values holding `[[wikilinks]]` - one `<ns><key> <cerbo:///<uuid>>` relation per resolved link; an unresolved one is kept as a string and listed
- Other frontmatter values - literals `<ns><key>`: strings, booleans, integers, ISO dates and date-times with their XSD type, one triple per list item, nested maps as a YAML string. Keys are percent-encoded where they are not IRI-safe (`Belongs to` - `Belongs%20to`).
- Keys starting with `_` (Tolaria app state such as `_favorite`) - dropped
- Obsidian `tags` / `aliases` - `schema:keywords` (without `#`) / `schema:alternateName`; aliases also resolve wikilinks. Inline `#tags` stay text.
- Frontmatter that cannot be parsed - kept at the top of `page.md` in a `yaml` code block and listed in the report
- Obsidian board (`*.canvas`, JSON Canvas) - a Canvas object (`rdf:type cerbo:Canvas`, its `canvas.json` in canonical form) titled with the file stem, in the virtual folder of its path. Cards, edges, groups, colours, positions and unknown fields are kept. A `file` card's vault-relative path (`notes/Ann.md`, `attachments/photo.png`, `other.canvas`) becomes `cerbo:///<uuid>` of the page, attachment or canvas imported from that path, keeping its `subpath`; a path not in the source is kept as written and listed as an unresolved link. Links in text cards are rewritten like links in notes, and links in notes to a board point at its canvas. A `.canvas` file that is not valid JSON Canvas does not stop the import: it becomes an attachment and is listed with the reason.
- Skipped and listed: Obsidian `.excalidraw.md` files, Tolaria `views/`, symbolic links. Left out silently: `.obsidian/`, `.git/`, `.trash/` and every other hidden file or folder.

`<ns>` is the import's own namespace `cerbo:///<uuid>#` (`cerbo://<vault>/<uuid>#` in the graph), where `<uuid>` is the one Ontology object titled `<Format>: <source folder name>`. That object records the source as a `file://` URL (`schema:url`), the format (`cerbo:importFormat`) and the import time, and its `meta.ttl` declares every class and property the import used. Its prefix, the source folder name slugified (`braindump`, or `braindump-2` when taken), is registered in `cerbo.toml` (`[prefixes.<prefix>]`), so annotations can write `[Text]{braindump:Journal}`.

**One import per source:** importing a folder into a vault that already holds an import of the same folder (same canonical path, in any format) fails before anything is written, naming the earlier import's date and format. `--dry-run` with `--vault` runs the same check. `--force` imports a second copy. Updating an earlier import is not supported.

**Target outside the source:** the target vault (from `--vault`, `--new` or the prompt) may not be the source folder or lie inside it, since the source is never written; such a target is refused before anything is created. Only one import runs into a vault at a time; a second one started meanwhile is refused.

**All or nothing:** objects are written to `.cerbo-import-staging/` at the vault root first and then moved into `vault/`; the prefix map is updated last. A failed import leaves the vault's pages and prefix map as they were; should some moved objects not go back to the trash, the next import into that vault finishes the cleanup. If an import was killed while moving objects, the objects already moved stay visible until the vault is next opened: every `cerbo` command that works on that vault, and the desktop app when it opens the vault, first moves them to the trash and says how many on stderr (`Took back N objects left by an interrupted import into <path>`). An import still running into the vault is left alone. After the import the semantic index is brought up to date, so `cerbo page backlinks` and `cerbo sparql` see the new pages without `cerbo index`; should that fail, the import still succeeds and the report carries a warning.

**Report:** the human report says `Imported N pages and M attachments (size) into "<vault>" (<id>)`, or `Imported N pages, K canvases and M attachments ...` when the source has boards (`Dry run: would import ...` with `--dry-run`), the source and format, the ontology and prefix, the counts of rewritten links (in notes and in canvas cards), relations and dropped heading fragments, then the lists that need attention: skipped files, unreferenced files, unresolved links (with the note or board and, for frontmatter, the key), ambiguous links (with the chosen target and the candidates), renamed slugs, frontmatter errors and canvas files that are not JSON Canvas. Warnings go to stderr. With `--json` the report is one JSON object with the fields `vault` (`{id, name, path}`; `null` on a dry run), `source`, `format`, `formatReason`, `dryRun`, `pages`, `attachments`, `attachmentBytes`, `relations`, `links`, `droppedFragments`, `ontology` (`{uuid, title, namespace, prefix}`), `skipped`, `unreferenced`, `unresolved` (`[{note, link, property}]`), `ambiguous` (`[{note, link, chosen, candidates}]`), `renamedSlugs` (`[{note, from, to}]`), `frontmatterErrors` (`[{note, error}]`), `canvases` (the number of Canvas objects), `canvasErrors` (`[{canvas, error}]`, boards imported as attachments), `recovered` and `warnings`.

Examples:

```
# See what an Obsidian vault would become, without writing anything
cerbo import-vault ~/Notes --dry-run

# Import it into a registered vault
cerbo import-vault ~/Notes --vault 3f2a

# Import a Tolaria vault into a new vault named Braindump
cerbo import-vault ~/Sync/Tolaria/Braindump --from tolaria --new ~/cerbo/braindump.cerbo --name Braindump --json
```

## index

Rebuild metadata (annotations.ttl) from page content, report broken links, and bring the semantic index up to date. Used for recovery after manual edits or bulk imports. Backlinks are not files; see `cerbo page backlinks` and SEMANTIC INDEX.

Usage: `cerbo index [OPTIONS]`

Without options the command indexes every registered vault (see `cerbo vault list`), plus the vault around the current directory should it not be registered; a registered vault whose directory is missing is skipped with a warning. With more than one vault, each vault's name is printed on stderr before its warnings, and the summary adds up all of them. A vault that cannot be indexed (for example because another Cerbo process holds its index) does not stop the others: it is named on stderr after the summary and the run exits non-zero.

Options:
- `--vault <ID|PATH>` - Index only this vault: a vault ID from `cerbo vault list`, or a vault path
- `--page <UUID>` - Index only a single page (incremental mode), in the vault around the current directory if the page is there, otherwise in the registered vault that holds it. Cannot be combined with `--vault`: `cerbo index --vault <id> --page <uuid>` exits non-zero with "Cannot specify both --vault and --page".
- `--no-backfill-slug` - Skip backfilling missing `cerbo:slug` values into `meta.ttl`
- `--embeddings` - Also compute the embeddings of every page whose content changed since its last embedding and refresh the similarity links (see SEMANTIC SEARCH). The first run on a vault creates its embeddings and may download the model.
- `--json` - Output result as JSON with pages_processed, links_found, annotations_found, triples, slugs_backfilled, legacy_backrefs_removed, path_errors, collisions, errors, vault_errors (the number of vaults that could not be indexed), and with `--embeddings` also embedded

**Behavior:**
- Without `--page`: Full rebuild of each vault in scope. Every page's `annotations.ttl` is regenerated and its links are counted; a link to an object that does not exist is reported as broken on stderr. No file of a link target is written. The semantic index is then rebuilt from the vault files, so it matches them afterwards; the previous index keeps answering until the new one is complete.
- With `--page <UUID>`: Updates only the annotations of that one page, checks its links, and replaces only that page's triples in the semantic index.
- With `--embeddings`: after the above, every page of the vault (also with `--page`) whose title or `page.md` changed since its last embedding is embedded, vectors of deleted pages are dropped, and the `cerbo:similarTo` links are recomputed. Unchanged pages are not embedded again. Progress goes to stderr.
- The summary reports the number of triples in the semantic index; with `--embeddings` it also reports the number of pages embedded. With `--json` these are the numeric fields `triples` and `embedded` (`embedded` only with `--embeddings`).
- If the semantic index has to be built first, its progress goes to stderr.
- Idempotent: Running twice produces identical files and an index that answers every query identically
- Continues past an object it cannot read or write, then reports every one of them by UUID on stderr. An object whose `meta.ttl` names more than one object class is reported and left untouched: it is neither indexed nor given a slug.

**Exit status:** `cerbo index` exits non-zero if any object could not be read or written, naming each on stderr, if the semantic index could not be updated (for example because another Cerbo process held it for more than 5 seconds), if any vault in scope could not be indexed, or, with `--embeddings`, if the embedding model is unavailable (see SEMANTIC SEARCH). The vault files are written either way. A run that exits zero has fully rebuilt the vault's metadata.

**When to use `--page`:**
- Immediately after your own edit to one page, to refresh just what that page declares

`--page` cannot repair a vault; it only looks at the named page. After bulk imports or a crash, run a full-vault reindex (`cerbo index` with no `--page`).

## sparql

Run a read-only SPARQL 1.1 query against the vault's semantic index (see SEMANTIC INDEX). Before answering, the index picks up pages added, edited or deleted outside Cerbo; the first query builds it, with progress on stderr.

Usage: `cerbo sparql [OPTIONS] <QUERY|->`

Arguments:
- `QUERY` - The query text. `-` reads the query from stdin.

Options:
- `--file <PATH>` - Read the query from a file instead (cannot be combined with `QUERY`)
- `--vault <PATH>` - Explicit vault path (default: discover from the current directory like Git)
- `--json` - Print SELECT and ASK results as SPARQL 1.1 Query Results JSON, and CONSTRUCT and DESCRIBE results as JSON-LD. Nothing else is printed to stdout.

**Output without `--json`:**
- SELECT: a table with one column per variable, a header line and a rule. IRIs are shown bare and literals by their value; an unbound variable is an empty cell. Use `--json` for exact terms.
- ASK: `true` or `false`
- CONSTRUCT and DESCRIBE: a Turtle document

**Predeclared prefixes:** a query may use these without a `PREFIX` line: `cerbo:` (`cerbo://system/ontology/`), the built-in prefixes `schema:` (`https://schema.org/`), `foaf:`, `dcterms:`, `skos:`, `rdf:`, `rdfs:`, `owl:` and `xsd:`, and every prefix in the vault's `cerbo.toml` (`[prefixes.*]`). A vault map entry overrides a built-in prefix, and a `PREFIX` in the query overrides both.

**What the graph holds:** each object's `meta.ttl` and `annotations.ttl` triples, plus `<page> schema:citation <target>` for every distinct object link in its `page.md` (links to missing objects included). A Database object adds its rows: each row is `cerbo://<vault>/<uuid>#row/<table>/<row id>` (a row without an id is `~<n>` by position, which is not stable), typed with its table's own class and the table's `class` when set, with an `rdfs:label` from its first column and one triple per filled cell, using the column's `property` or `<database>#column/<table>/<column>`. Cells are typed literals by column type (`xsd:string`, `xsd:decimal` or `xsd:double` with an exponent, `xsd:boolean`, `xsd:date`, `xsd:dateTime`, `xsd:duration`) or IRIs (`url`, `email` as `mailto:`, `ref`, `page`, `file`, and `enum` options that have an `iri`, which are also typed with the column's `class`); a cell that does not fit its column is left out. Each table is also a `sh:NodeShape` with one `sh:property` per column (`sh:path`, `sh:name`, `sh:order`, `sh:datatype`, `sh:nodeKind`, `sh:class`, `sh:in`, `sh:maxCount`, and `qudt:hasUnit` for a number column's unit). Changes to `schema.toml`, `tables/*.csv` or the vault's prefix map are caught up like page changes. IRIs in the graph are absolute: `cerbo://<vault>/<uuid>` (see LINKS AND ANNOTATIONS). Each object's triples are in the named graph that is its own IRI. Once the vault has embeddings, the graph `cerbo://<vault>/graphs/similarity` also holds `<page> cerbo:similarTo <other>` for each page's closest pages (see SEMANTIC SEARCH). Without `FROM` or `FROM NAMED`, the default graph is the union of all graphs, so plain patterns see every object.

**Read-only:** SPARQL UPDATE (`INSERT`, `DELETE`, `LOAD`, ...) is refused with a non-zero exit: vault data is changed through files, not the index.

**Exit status:** non-zero when the query does not parse (stderr gives the parser's message with the `line:column` position of the error), when it fails while running (for example `SERVICE`, which is not supported), for an update, or when the index is busy for more than 5 seconds.

## search

Find pages for a text, best first. By default (`--mode hybrid`) Cerbo ranks the pages twice, by their words with the word index and by meaning with the embeddings, and merges the two rankings, so an exact name, a model number or a rare word is found as well as a page that says the same thing in other words or in another language (a Russian query finds an English page). The word index is built with the semantic index in every vault and needs no model; the ranking by meaning needs embeddings: run `cerbo index --embeddings` once per vault (see SEMANTIC SEARCH).

Usage: `cerbo search [OPTIONS] <TEXT>`

Options:
- `--mode <MODE>` - How to rank the pages (default `hybrid`):
  - `hybrid` - The word ranking and the meaning ranking, merged with reciprocal rank fusion (each page scores `1/(60 + rank)` in each ranking that has it among its top `max(50, 5 × N)` pages). In a vault without embeddings, or when the model cannot be loaded, it returns the word ranking alone, and says so on stderr.
  - `meaning` - Closest in meaning only, as `cerbo search` did before hybrid search. Needs embeddings.
  - `words` - The word index only: Russian and English word forms match (`анализатора` finds `анализатор`, `analyzers` finds `analyzer`), any word of the text matches, and a word in the title weighs more than one in the page's types and annotations, which weighs more than one in the text. A text wholly in double quotes (`'"cerbo:///"'`) matches only the pages whose title or text holds that exact text, case-insensitive, link targets included. Needs no embeddings.
- `--limit <N>` - Return at most N pages (default 10, at least 1)
- `--type <CLASS>` - Keep only objects with this `rdf:type`, for example `schema:WebPage`. Repeat to require several.
- `--annotated <TYPE>` - Keep only pages with an annotation of this type, for example `schema:Place`. Repeat to require several.
- `--vault <PATH>` - Explicit vault path (default: discover from the current directory like Git)
- `--json` - Print only a JSON array of hits (see below)

`CLASS` and `TYPE` are `prefix:Name` (with the same predeclared prefixes as `cerbo sparql`), `<IRI>` or an absolute IRI. Filters apply before `--limit`, in every mode: Cerbo keeps looking further down each ranking until N pages pass or the vault has no more. Agent memories (`cerbo:AgentMemory`) are always left out the same way, so they never take a result slot.

**Output without `--json`:** one line per page, `<score>  <uuid>: <title>`, followed by ` › <section>` when the page was found through one of its sections. The score depends on the mode: in `hybrid` the merged score divided by the best one possible (0 to 1, 1 for a page first in both rankings), in `meaning` the cosine similarity (higher is closer), in `words` the BM25F score (higher is better). Scores compare pages within one search only.

**Output with `--json`:** stdout holds only a JSON array of objects with the fields `uuid`, `title` and `score`. A page found through a section also has `section`, the heading path of that section (headings joined with ` › `, for example `2026-03-14 › Bike`); a section that holds short neighbours merged into it lists the heading path of each, joined with `; ` (for example `Day 2; Day 3`); a page short enough to be embedded whole has none. In `hybrid` mode every hit also has `matched`, the rankings that found it (`["words"]`, `["meaning"]` or `["words", "meaning"]`), and a hit found by words has `snippet`, about a line of its text around the match; in `words` mode every hit has `snippet`.

**Note on stderr:** when `hybrid` used only the word ranking, a line `Note: ...` on stderr says why (for example that the vault has no embeddings yet). The exit status is still zero, and stdout is unchanged, also with `--json`.

**Fresh results:** before searching, the word index catches up with pages added, edited or deleted since the last search; in `hybrid` and `meaning` mode, pages changed since their last embedding are embedded again too, so a page saved a moment ago is found. Saving a page never computes an embedding itself.

**Exit status:** non-zero when the text is empty (or empty between its double quotes), when a filter names an unknown prefix, or when the index is busy for more than 5 seconds; in `meaning` mode also when the vault has no embeddings yet (the message says to run `cerbo index --embeddings`) or when the embedding model is unavailable.

**Earlier releases** ranked `cerbo search` by meaning only and failed in a vault without embeddings; `--mode meaning` gives that ranking.

## similar

Find the pages closest in meaning to a page, best first, without the page itself. Needs embeddings: run `cerbo index --embeddings` once per vault. Pages are compared as a whole (the mean of their section vectors), so there is no `section` and no `--mode`.

Usage: `cerbo similar [OPTIONS] <UUID>`

Options: the same as `cerbo search` except `--mode` (`--limit`, `--type`, `--annotated`, `--vault`, `--json`). The output is that of `cerbo search --mode meaning`: one line per page, `<score>  <uuid>: <title>` with the cosine similarity as score, or with `--json` an array of `{uuid, title, score}`.

**Exit status:** non-zero with "Object not found" when `UUID` is not an object of the vault, when the vault has no embeddings yet, when the embedding model is unavailable, when a filter names an unknown prefix, or when the index is busy for more than 5 seconds. An object without a page (for example an attachment) has no similar pages.

## daemon

Start, stop and inspect `cerboid`, the daemon that owns every registered vault of the user. The desktop app, `cerbo` and agents are its clients; it gives them one write queue, one semantic index and one place that asks for permission (see AGENT PERMISSIONS). It listens on `$XDG_RUNTIME_DIR/cerbo/cerboid.sock` (without that variable, `run/` under the cache directory), a socket in a directory only you can enter. One daemon runs per user; a second one exits at once (with status 0, but non-zero when systemd started it for the socket, so the failure is visible). It picks up `cerbo vault add` and `remove` while running, and holds the desktop app lock for as long as it runs, so bulk vault rewrites stay skipped.

Usage: `cerbo daemon <SUBCOMMAND>`

### Subcommands:

- `cerbo daemon start [--json]` - Start `cerboid` in the background and wait until it accepts connections. Nothing happens when it already runs. A running daemon of an older protocol version is replaced first (see "Updates" below) and the command prints `Replaced the old cerboid (pid N) of protocol M ...`. `cerboid` is taken from `$CERBOID_BIN`, else from the directory of `cerbo`, else from `PATH`. With `--json`, `{"running", "started", "pid", "socket", "replaced"}`, where `replaced` is `null` or `{"pid", "protocol", "signalled"}` of the old daemon.
- `cerbo daemon stop [--json]` - Ask the daemon to stop. It finishes the writes it has queued, ends approval requests that nobody answered, and exits. Not running is not an error.
- `cerbo daemon status [--json]` - Print whether the daemon runs: version, process id, uptime, memory use, the socket and every vault it serves with its agent level, and how many approval requests wait. Exits 1 when it does not run. With `--json`, `{"running", "version", "protocol", "pid", "uptime_secs", "memory_kb", "socket", "pending_approvals", "vaults"}`.

A client and a daemon of different protocol versions cannot talk to each other (protocol 5 added the `resync` event, with which a window or command that fell behind is told to read the feed and the approvals again, and the `ephemeral` flag of a new session; protocol 7 added the `remote_ahead` event of the background fetch and the `remote_changes` flag of `subscribe`, see git).

**Updates.** `cerboid` keeps running when Cerbo is updated. The desktop app, `cerbo daemon start`, the daemon-first commands, `cerbo agent` and `cerbo mcp` replace a running daemon whose protocol version is lower than their own, so nobody has to stop it by hand: they ask it to exit, wait up to 10 seconds, then start a new `cerboid` and connect to it. The old daemon stops taking connections, finishes the writes in its queue, ends its agent sessions and rejects the approval requests that wait, both with the reason "Cerbo was updated", and exits. The request names the client's protocol version and only a daemon of a lower one exits for it, so it never stops a new daemon another client has just started. A daemon too old to understand that request is sent SIGTERM, to the process id in its lock file (else, when the lock file names none, the `cerboid` process behind the socket) and only after checking that this process owns the daemon socket; when the lock file names another process, nothing is signalled and the command fails naming that process id. A daemon still running after 10 seconds also makes the command fail, naming its process id; stop it with `cerbo daemon stop` (or `kill`). When two clients start at once, one new daemon runs afterwards and both use it. A daemon of a *higher* protocol version is never stopped by a client: the client fails with "this cerbo (protocol N) is older than the running cerboid (protocol M); update Cerbo". After such a replacement the desktop app shows "Restarted Cerbo's background service after an update" in the Agent tab's status line, and a command prints a line saying so on standard error.

`stop` and `status` work across versions: they use a version-independent administration line, and for a daemon too old to know it, `stop` ends the process with SIGTERM (by the process id the daemon wrote into its lock file, else the `cerboid` process behind the socket); `status` then reports the mismatch and what to do (an older daemon is replaced by the next command or `cerbo daemon start`; a newer one means this `cerbo` needs an update), with `--json` `{"running", "protocol_mismatch", "protocol", "expected_protocol", "version", "pid", "uptime_secs", "socket"}`. Vault files are never in a daemon-only format, so everything keeps working without it.

**Daemon-first commands.** `cerbo page list|create|read|write|delete|move|backlinks`, `cerbo search`, `cerbo similar` and `cerbo sparql --json` use the daemon when it runs and work on the vault files directly when it does not, so scripts run the same on a machine without the service. The daemon serves only registered vaults; a command for any other vault works on its files. A daemon that runs (it holds its lock) but does not answer within a few seconds, or speaks a protocol version it cannot be replaced from (see "Updates"), is never bypassed: the command fails and says why, so the files are not written behind the daemon's back. A daemon of an older protocol version is replaced and the command then goes through the new one. Set `CERBO_NO_DAEMON=1` to skip the daemon.

## mcp

Run an MCP (Model Context Protocol) server on standard input and output, so an agent CLI such as OpenCode or Claude Code can work with one vault. The server holds no vault itself: it forwards each tool call to the daemon, starts the daemon when it is not running (or says why it cannot), and exposes exactly one vault; a page of another vault is reported as not found.

Usage: `cerbo mcp --vault <NAME|ID|PATH> [--name <NAME>] [--socket <PATH>]`

Options:
- `--vault <NAME|ID|PATH>` - The vault to expose: a registered vault's name or ID, or its path. An unregistered vault is refused at once.
- `--name <NAME>` - The agent's name in the change log and in approval requests. Default: the name the MCP client gives itself.
- `--socket <PATH>` - Connect to this Unix socket instead of the user's daemon socket, and never start a daemon. Default: the `CERBO_SOCKET` environment variable. The daemon sets it for the agents it runs in a sandbox, where it names the session's own socket; the connection is an agent connection bound to the one `--vault`.

Tools, always offered: `guide`, `page_list`, `page_read`, `search_hybrid`, `search_text`, `search_semantic`, `page_backlinks`, `page_links`, `attachment_list`, `attachment_read`, `sparql_query`, `ontology_list`, `ontology_read`, `index_status`, `trash_list`, `view_list`, `view_read`, `memory_list`, `memory_read`, `database_list`, `database_read`, `canvas_list`, `canvas_read`, `session_list`, `session_read`. `guide` returns one of four guides, chosen with `topic`: `usage` (the default: which search to use, how to read scores), `management` (safe editing, folders, links, deleting, approvals, files outside the vault) and `ontology` (annotations, the known ontologies `schema`, `foaf`, `dcterms`, `skos`, `rdf`, `rdfs`, `owl` and `xsd`, what the RDF graph holds, SPARQL recipes, creating types) and `memory` (what is worth remembering, the four kinds, saving and deleting memories). Each is written for what this session may do. The server instructions, a single text in MCP, carry a short summary and name the topics, and the guides are also the resources `cerbo://system/guide/usage`, `cerbo://system/guide/management`, `cerbo://system/guide/ontology` and `cerbo://system/guide/memory` (Markdown) for clients that show resources. Each guide, with every section, is the skill `.agents/skills/cerbo-mcp-<topic>/SKILL.md` for agents that run outside the daemon's sandbox. `ontology_list` shows the prefixes usable in annotations `[Text]{prefix:Type}`; `ontology_read` the types and properties a vocabulary declares (the bundled Schema.org and FOAF objects declare theirs; a prefix with no ontology object declares none, but any name of a built-in vocabulary works). `search_text` ranks pages by their words with the word index, which every vault has and which needs no model: Russian and English word forms match, any word of the query matches, a title match weighs most, and each hit has a `score` (comparable within one query only) and a `snippet`; a query in double quotes matches only the pages whose title or text holds that exact text (case-insensitive), link targets included. Memories are left out. `search_hybrid`, the search the `usage` guide recommends first, merges the word ranking and the meaning ranking with reciprocal rank fusion and returns `{hits, note?}`; each hit has `uuid`, `title`, a `score` from 0 to 1, `matched` (`words`, `meaning` or both) and, when there is one, the `section` and the `snippet`. In a vault without embeddings, or when the model cannot be loaded, it returns the word matches with a `note` saying so. `search_text`, `search_semantic` and `search_hybrid` take the filters `type` and `annotated` (one `prefix:Name` each), applied before `limit`. A page is named by its UUID; an unknown one is an error result naming the UUID. `page_read` also returns the page's `version`; pass it to `page_update` as `base_version`, and the edit is refused with a conflict, leaving the page as it is, when the page changed after that read (at `auto` and at `approve`; the check runs in the write queue right before the write). Without `base_version`, an `auto` edit replaces whatever the page holds.

Tools that change the vault, offered only when the vault's agent level is `auto` or `approve`: `page_create`, `page_update`, `page_rename`, `page_move`, `page_delete`, `page_add_link`, `page_restore`, `ontology_create`, `ontology_add_type`, `ontology_import`, `index_rebuild`, `view_create`, `view_update`, `view_delete`, `database_create`, `database_edit`, `canvas_create`, `canvas_edit`, `memory_create`, `memory_update`, `memory_delete`, `attachment_create`, `attachment_rename`, `attachment_move`, `attachment_delete`. `ontology_create` makes a vocabulary owned by the vault (an Ontology object whose namespace is `cerbo:///<uuid>#`, with a new prefix in `cerbo.toml`; the prefix must be unused, also by the built-in ones) and `ontology_add_type` declares a class in it (name, label, optional comment and parent type); a type that already exists is returned unchanged, and bundled or imported vocabularies refuse new types. `ontology_import` fetches an ontology file from an http or https address (size and time limited; never `file:`) and stores it as an Ontology object, with `prefix` and `namespace` given together it registers the prefix too; like any other change it applies at once at `auto` and waits for a person's approval at `approve`, and a bad address or a prefix in use is refused before anyone is asked. `index_status` says whether the semantic index is built, usable and current: `pages` and `embeddedPages` count pages, memories apart (`embeddedMemories`); `stalePages` counts pages changed since their last embedding, which the next search by meaning embeds again; `graphStale` says the graph needs a rebuild; `stale` is true when either holds; `wordIndex` is `current`, `stale` or `missing`. `index_rebuild` rebuilds the graph without embeddings. `page_delete` moves the page to the vault trash; `trash_list` lists the trash (newest first) and `page_restore` puts the newest entry of a UUID back, unchanged, and is refused when that UUID is live or not in the trash. No tool empties the trash. At `approve` a call waits until a person answers (see `cerbo approvals`), up to the approval time limit; the server waits for the daemon's answer that long (plus a minute), so a late approval is reported as a success, never as a failure that applies later. If the daemon does not answer in time the server closes the connection: a change still waiting for approval or in the write queue is then dropped, but one being applied at that moment may still go through, so the agent is told to read the page again before retrying. The tool list follows a change of the level while the server runs.

`page_create`, `database_create` and `canvas_create` take `temporary: true` (`memory_create`, `view_create` and `ontology_create` refuse it): the object is then made outside the vault, in Cerbo's cache directory, and the desktop window opens it at once with a bar that offers "Save to Vault" and "Discard". Such a temporary object is meant for a detailed report that does not fit a chat reply; the server instructions tell the agent to make one and to answer with a short summary and a link. The call never waits for approval and its answer carries `temporary: true`, as do the read, update and edit tools used on it by UUID. A temporary object is in no list, search, backlink or graph, is never committed or synced, and is deleted when the desktop app quits and again when it starts; only a person saves it into the vault, where it keeps its UUID. `page_delete` deletes it at once, without the trash. With no desktop window connected to the daemon (a headless `cerbo agent run`, say) the call fails and nothing is made.

Session history: `session_list` lists the stored sessions of this vault, newest first, with their id, agent, title, state and times; sessions of all agents of the vault are included. `session_read` returns the stored feed of one session of this vault (messages, tool calls, page changes, approvals and outcomes) as `{seq, at, body}` events, paged with `after_seq` and `limit` (default 100, at most 1000). Both are read-only and listed at every level. An agent connection may only list its own vault's sessions and read sessions of that vault; listing every vault, an unknown or another vault's session, and every other session operation are refused.

Attachments: `attachment_list` lists the files attached to a page or to the whole vault, and `attachment_read` returns one with its title, media type, size, folder and the path of its stored file (no path while its bytes are not downloaded). `attachment_create` adds a file as an Attachment object from `file`, an absolute path or a `file://` address, or from `url`, an http or https address (exactly one of the two, at most 256 MiB), with an optional `title` and folder `path`; the source is copied and kept, and the answer carries the new UUID and `reference`, the markdown that shows or links the file in a page. A file the person sent with a message of the session needs only the vault's write permission and gets the name the person's file had; any other file is judged by HOST ACCESS for reading: refused when host access is off or the place is never available, added when the user allowed its folder, and otherwise held for the user's approval even at `auto`. `attachment_rename` changes the title (the stored file keeps its name), `attachment_move` the folder, and `attachment_delete` moves the attachment to the vault trash without editing the pages that link to it; `page_restore` puts it back. Each refuses a UUID that is not an attachment.

Databases: `database_list` lists the vault's Database objects as uuid, title, virtual path and table names, and `database_read` returns one with each table's `class` (what a row is), columns (name, type, referenced table and, where set, `multiple`, `unit`, `unit_iri`, `property`, `class` and `options`), row ids and rows, and `warnings` for semantic names that do not resolve; databases have no page, so the page tools do not show them. `database_create` makes a database with the table `Table` and the column `Name`, in an optional folder. `database_edit` applies one edit, a JSON object with `kind`: `addTable`, `renameTable`, `deleteTable`, `setTableClass`, `addColumn`, `renameColumn`, `setColumnType`, `updateColumn`, `renameOption`, `deleteColumn`, `addRow`, `updateRow`, `deleteRow` or `assignIds`, with the same rules as the desktop grid (a cell must fit its column type or nothing is written), and returns the database after the edit with the id of an added row. Column types are `string`, `number`, `bool`, `date`, `datetime`, `duration` (ISO 8601), `url`, `email`, `enum` (one of the column's `options`), `ref`, `page` and `file` (an Attachment object); `multiple` columns (`enum`, `ref`, `page`, `file`) hold several values, given as an array or as one text with a value per line. `updateColumn` {table, column, type?, ref?, multiple?, unit?, unit_iri?, property?, class?, options?} changes only what is given (an empty `unit`, `unit_iri`, `property` or `class` clears it, `options` replaces the list of `{value, iri?}`); `setColumnType` is its alias for a type alone; `renameOption` renames an `enum` option and the cells that hold it; `setTableClass` says what each row is. Names such as `property`, `class` and an option's `iri` are prefixed names of the vault's prefix map or `<IRI>`s, and never make a write fail. Databases are part of the semantic index: each row is a resource `cerbo://<vault>/<uuid>#row/<table>/<row id>` with `rdfs:label`, its table and class as types and one triple per filled cell (typed literals or IRIs; a cell that does not fit its column is left out), and each table's columns are a SHACL `sh:NodeShape`, so `sparql_query` can ask about rows; a database is reindexed after every edit. Both are judged like page writes and show what they change on the approval card. `page_delete` and `page_restore` also trash and restore a database.

Canvases: a Canvas object is a board of cards and arrows stored as JSON Canvas in `canvas.json`. `canvas_list` lists the vault's canvases as uuid, title, virtual path and the numbers of `nodes` and `edges`; `canvas_read` returns one with its `version`, nodes (`text`, `file`, `link` and `group` cards, with position and size) and edges, and gives each `file` card naming a vault object (`cerbo:///<uuid>`) that object's title as `objectTitle`; it is refused, naming what the object is, for anything that is not a canvas. `canvas_create` makes an empty canvas in an optional folder. `canvas_edit` takes a list of `operations` (`addNode`, `updateNode`, `removeNode`, `addEdge`, `updateEdge`, `removeEdge`) applied in order and all or none: a node or edge without an id gets one, removing a node removes its edges, `updateNode` and `updateEdge` change only the given `fields` (`null` removes an optional one), and a failing operation is named (`operations[1] (addEdge): ...`) with the canvas left unchanged. With `base_version`, the `version` of `canvas_read`, a canvas changed since is refused with a conflict. It returns the canvas after the edit, the ids `added` in order and the node and edge counts. File cards and `cerbo:///` links in text cards are links of the canvas (it shows in backlinks), and an edge between two file cards labelled with a prefixed name or `<IRI>` is a triple between their objects. Both writes are judged like page writes; the approval card counts the nodes and edges added, changed and removed. `page_delete` and `page_restore` also trash and restore a canvas.

Memories: what an agent remembers about the vault is kept in the vault as Memory objects (`rdf:type cerbo:AgentMemory`; title, one-line `schema:description`, `cerbo:memoryKind` `user`, `feedback`, `project` or `reference`, and the body in `page.md`, new ones in the folder `Agent memory`). The server instructions list every memory, grouped by kind, as `- <title> — <description> (<uuid>)`, at most 200, read when the server starts. `memory_list` lists them as `{uuid, title, description, kind}`; `memory_read` returns one with its `body`. `memory_create` creates a memory; `memory_update` replaces the title, description, kind and body of the one named by `memory`, and is refused with a conflict when `base_version` is not the `version` `memory_read` returns now; `memory_delete` moves one to the trash. All three are applied at once at `approve` and `auto`, without asking a person, and refused at `read`; they change only memories (a page's UUID is refused). In a git-backed vault each is committed at once in a commit holding only that memory's files, with `Cerbo-Trigger: memory`; other uncommitted changes stay uncommitted. Page tools (`page_list`, `page_read`, `page_update`, the searches and the other page changes) leave memories out. A memory links to the objects it is about with `cerbo:///<uuid>` in its body; `page_read`, `database_read`, `canvas_read`, `view_read` and `ontology_read` (for a prefix with a vault ontology) return those memories as `memories`, `{uuid, title, description, kind}` ordered by title, read from the files at the time of the call.

Register it with an agent CLI like any stdio MCP server, for example in OpenCode's `opencode.json` and with Claude Code:

```
{ "mcp": { "cerbo": { "type": "local", "command": ["cerbo", "mcp", "--vault", "Notes"] } } }

claude mcp add cerbo -- cerbo mcp --vault Notes
```

## approvals

Answer the changes agents wait to make in vaults set to `approve`, and read what agents changed. The queue lives in the daemon, so a request stays until someone answers it, also when no app was open when it was asked; the desktop app and these commands see the same queue. A request nobody answers within 10 minutes (set `approval_timeout_secs` in `agents.toml` in the config directory to change it) counts as rejected and the agent is told it timed out.

Usage: `cerbo approvals <SUBCOMMAND>`

### Subcommands:

- `cerbo approvals list [--vault <VAULT>] [--json]` - List the pending requests: number, agent, what it wants to do and where, when it expires, a one-line summary and, for an edit or a new page, the difference as a unified diff.
- `cerbo approvals approve <ID> [--json]` - Apply the change; the agent is told it succeeded.
- `cerbo approvals reject <ID> [--json]` - Leave the vault unchanged; the agent is told the request was rejected.
- `cerbo approvals log <VAULT> [--limit <N>] [--json]` - The last N (default 50) changes agents applied to the vault, newest last: time, agent, action and page. With `--json`, an array of `{time, vault, page, agent, action, approved}`.

These commands need a running daemon, except `log`.

The queue also holds the tool requests of agent sessions (see `cerbo agent`): an agent that wants to run one of its own tools, such as a shell command, shows up as a request whose action is `tool`, with the agent's title for the tool and the session it belongs to. Approving it lets the agent run that tool once; rejecting it, or letting it expire, tells the agent no. Pending requests of a session are rejected when the session ends.

## agent

Run an agent, OpenCode, Claude Code (through the ACP adapter `claude-agent-acp`), Codex (through `codex-acp`), Antigravity (through `agy acp`) or Agilo (the agent built into Cerbo, see below), on a vault without a window, and look after the agent sessions of the daemon. The daemon owns the agent process, so a session keeps running when the desktop app is closed; these commands only ask the daemon (and start it if it does not run). The agent works on the vault through `cerbo mcp` and is held to the vault's agent level (`cerbo vault agent`); it runs in a bubblewrap sandbox (see AGENT PERMISSIONS). Each session is stored, with its messages, tool calls and outcomes, under `$XDG_DATA_HOME/cerbo/sessions/<vault-id>/` (owner-only), outside the vault.

Usage: `cerbo agent <SUBCOMMAND>`

### Subcommands:

- `cerbo agent run --vault <VAULT> [--agent opencode|claude|agilo|codex|antigravity] [--json] [--timeout <SECONDS>] "<PROMPT>"` - Start a session on the vault, wait until the agent is ready, send the prompt, wait for the agent's turn to end and print its final answer. The session ends with the command, on every way out of it: after an error, on `SIGINT` or `SIGTERM` (the turn is cancelled and the command exits `130` or `143`), and even when the command is killed outright, because the session is made for this connection and the daemon ends it when the connection closes. Its transcript stays in the store. `--agent` defaults to `opencode`. With `--timeout`, a turn that has not ended after that many seconds is cancelled and the command exits 4. With `--json` the whole transcript is printed as one JSON object: `{"session", "vault", "agent", "exit_code", "stop_reason", "rejected", "timed_out", "error", "text", "events"}`, where `events` are the session's feed entries (`{"seq", "at", "body"}`). Under `read` and `auto` no person is needed. Under `approve` a change waits for an answer from any client (`cerbo approvals`, or the app) and counts as rejected when nobody answers within the approval time limit (`approval_timeout_secs` in `agents.toml`, default 10 minutes), so a cron job never hangs.
- `cerbo agent list [--all] [--json]` - The running sessions, one per line: session id, vault, agent, state (`starting`, `idle`, `working`) and title. A session whose agent stopped with a daemon that has since restarted shows as ended (its feed ends with `ended`, reason `daemon restarted`). With `--all` also ended and failed ones. With `--json`, an array of session objects.
- `cerbo agent stop <SESSION> [--json]` - End a session: its waiting approvals are rejected and the agent process stops. `SESSION` is the id from `cerbo agent list`, or the start of it when that is unambiguous.
- `cerbo agent agilo [--base-url <URL>] [--model <MODEL>] [--api-key-stdin | --clear-key] [--json]` - Show or change the settings of Agilo. Without options it prints the base URL, the model and whether an API key is set (never the key). Options left out keep their stored value; `--api-key-stdin` reads the key from the first line of standard input, so it does not end up in the shell history or the process list; `--clear-key` removes it, for a local server that needs none.

**Agilo, the built-in agent.** Agilo ships with Cerbo as `cerbo-agilo`, beside `cerboid`, and needs no agent CLI of its own: it talks to any OpenAI-compatible Chat Completions API (`<base URL>/chat/completions`: OpenAI, OpenRouter, a company gateway, a local Ollama or llama.cpp server) with an API key. Its settings are `agilo.toml` in Cerbo's config directory (`$XDG_CONFIG_HOME/cerbo/agilo.toml`, mode 0600), written by `cerbo agent agilo` or the agent panel; the file is Agilo's login, so without it Agilo counts as not signed in. In the sandbox Agilo sees that file read-only and nothing else of yours. Its only tools are the MCP servers of the session, the vault's `cerbo` among them, so every change it makes goes through the vault's agent level like any agent's. It reads the vault's `AGENTS.md` into its instructions. An Agilo session lives as long as the daemon: it cannot be resumed after the daemon restarts.

**Signing in to OpenCode, Claude Code, Codex and Antigravity.** Cerbo looks for Claude Code's login in `~/.claude/.credentials.json`, for Codex's in `$CODEX_HOME/auth.json` (default `~/.codex/auth.json`), for OpenCode's in `~/.local/share/opencode/` (`auth.json` of OpenCode 1, or the non-empty `opencode.db` database of OpenCode 2 beside it) or in the `provider`/`providers` sections of its global `~/.config/opencode/opencode.json` (a provider's `settings.apiKey`, often a `{file:...}` secret), and for Antigravity's in `~/.gemini/antigravity-cli/antigravity-oauth-token` or its entry in the OS credential store (Secret Service service `gemini`, account `antigravity`). With OpenCode 2, session creation exports the stored model credentials with `opencode auth export --standalone` (in a private server, without starting your background service or loading your global or project OpenCode configuration), leaves out MCP-server OAuth credentials (`mcp_…` ids), and imports them with `opencode auth import --standalone` into the agent's own OpenCode store in its home (`$XDG_DATA_HOME/cerbo/agents/opencode/home`). It also copies only the `provider` and `providers` sections of your `opencode.json` into the agent home's `$XDG_CONFIG_HOME/opencode/opencode.json` (mode 0600), resolving each `{file:...}` reference to that file's content so a key file under your home still works inside the sandbox; the rest of the file (MCP servers, plugins, commands, agents, skills) is not copied. When `opencode auth export` is not supported (OpenCode 1), or only MCP credentials exist alongside an `auth.json`, the `auth.json` file is used directly instead. Provider configuration alone (with no `auth.json` or `opencode.db`) also counts as signed in. For Antigravity, if only the credential-store login exists, session creation copies the token into the agent home's own `~/.gemini/antigravity-cli/antigravity-oauth-token` (mode 0600) and sets `AGY_CLI_FORCE_FILE_TOKEN_STORAGE=1`, so the sandboxed CLI never needs the host keyring. Codex authentication is done with `codex login`; Antigravity with `agy`. When no login works, starting fails with `<Agent> is not signed in` and the sign-in hint.

**Exit status of `cerbo agent run`:**

- `0` - the turn ended normally and nothing was rejected.
- `1` - failure: the agent is not installed or not signed in, the sandbox is unavailable, the session could not start, the agent crashed (the message includes the end of its error output), the turn ended with an error or a refusal, or the daemon could not be used. Nothing is retried.
- `3` - the turn ended, but a change or a tool the agent asked for was rejected, by a person or because nobody answered before the deadline. The agent's answer is still printed; the vault is unchanged by the rejected requests.
- `4` - `--timeout` ran out; the turn was cancelled.
- `130`, `143` - the command was interrupted by `SIGINT` or `SIGTERM`; the turn was cancelled and the session ended.

Examples:

```
cerbo agent run --vault Notes "Summarize today's inbox page"
cerbo agent run --vault Notes --agent claude --timeout 600 --json "Tidy the Reading list page" > run.json
cerbo agent list
cerbo agent stop 4f2c
echo "$OPENAI_API_KEY" | cerbo agent agilo --base-url https://api.openai.com/v1 --model gpt-4.1-mini --api-key-stdin
cerbo agent run --vault Notes --agent agilo "What did I write about Berlin?"
```

## symlink

Build (or rebuild) a human-readable symlink tree at `<repo-root>/cerbo/`. Each note with a `cerbo:slug` value is exposed as a relative symlink named `<slug>.md` pointing directly to the page file inside the object store. Pages that declare a `cerbo:virtualPath` are nested inside corresponding subdirectories. The tree is rebuilt atomically: a new staging directory is written and then swapped into place so readers always see a consistent state.

Usage: `cerbo symlink [OPTIONS]`

The command discovers the vault using Git-style directory traversal: it walks up from the current directory looking for a `cerbo.toml` file. When no `cerbo.toml` is found before the filesystem root or a mount-point boundary, it exits non-zero with `not a cerbo vault (or any parent up to mount point)` on stderr. You can also specify an explicit vault path with `--vault`.

Options:
- `--vault <PATH>` - Explicit vault path (overrides Git-style discovery)
- `--json` - Output result as JSON with objects_scanned, leaves_created, dirs_created, path

**Behavior:**
- Symlinks are always relative (portable when the vault is moved or mounted elsewhere)
- Only notes are linked; other objects (attachments, ontologies, databases...) are skipped
- Objects missing `page.md` are skipped with a warning on stderr
- A note without a `cerbo:slug` is linked under a slug made from its title; only notes are linked
- Detects leaf-vs-leaf and dir-vs-leaf collisions and aborts with an error listing all conflicts
- Refuses to wipe `cerbo/` if it contains entries that were not created by cerbo (safe-wipe guard)
- `cerbo init` adds `/cerbo/` to `.gitignore` automatically

**When to use:**
- After `cerbo init` to create the initial symlink tree
- After creating or renaming pages (to refresh the tree)
- After moving the vault to a new location (symlinks are relative, so re-running fixes any stale links)

# AGENT PERMISSIONS

What an agent connected through `cerbo mcp` may do is set per vault, with `cerbo vault agent <VAULT> [read|auto|approve]`, and judged by the daemon on every write, so a change applies to connected agents at once. The setting lives in `agents.toml` beside `vaults.toml`.

**Agent sandbox.** The daemon runs the agent CLIs of the agent panel (OpenCode, Claude Code through `claude-agent-acp`, Codex through `codex-acp`, Antigravity through `agy acp`, and Agilo) inside a bubblewrap sandbox: the vault read-only, a private home for the agent under `$XDG_DATA_HOME/cerbo/agents/<agent>/home`, an empty `/home` and `/run`, a cleared environment and the host network (the agent needs its model API). Of your real home it sees its login file when there is one (`~/.local/share/opencode/auth.json`, `~/.claude/.credentials.json`, `~/.codex/auth.json`, `~/.gemini/antigravity-cli/antigravity-oauth-token`; OpenCode 2 credentials are imported into the agent home's own `opencode.db` before the start, and your real `opencode.db` is never mounted, while OpenCode's `provider`/`providers` config is copied into the agent home's `opencode.json` with `{file:...}` secrets resolved; a credential-store login of Antigravity is copied into the agent home's token file instead) and, read-only, what lets it work as your agent CLI does: the MCP servers of your own configuration (OpenCode's `mcp` table in `~/.config/opencode/opencode.json`; Claude Code's `mcpServers` in `~/.claude.json` and its personal plugins in `~/.claude/skills`, which is where home-manager puts its servers), and `~/.ssh` with your ssh-agent (`SSH_AUTH_SOCK`, when it lies under `$XDG_RUNTIME_DIR`), so it can use ssh when you ask. Your agenix secrets under `$XDG_RUNTIME_DIR/agenix` are visible too, for the servers' header helpers. A server whose name starts with `cerbo` is left out. Inside the sandbox the system `/etc/ssh/ssh_config` is a copy without its `Include` lines, which ssh would refuse there. It reaches the daemon only through its own session socket, named by `CERBO_SOCKET`, never the main one. The agent's built-in tools for reading and writing files are switched off; it keeps the shell and the web, and changes the vault only through `cerbo mcp`. Configuration found in the vault is not read: a vault's `opencode.json` and `.opencode/` (OpenCode), and its `.mcp.json`, `.claude/settings.json` and `.claude/settings.local.json` (Claude Code) cannot add tools or MCP servers, name one `cerbo`, or change what the agent may do; Claude Code is also put into its `default` permission mode at the start of every session, and never into `bypassPermissions`. The daemon refuses to sandbox a vault that is, holds or lies inside your home directory's private places: the agent homes, the daemon's own config directory, its session store (`$XDG_DATA_HOME/cerbo/sessions/`), runtime and socket directories, or the directory of an agent's login file; the error says which. A vault in the vault storage (`$XDG_DATA_HOME/cerbo/vaults/<slug>.cerbo/`) is sandboxed as usual. What the agent sends is bounded: one message or thought chunk is cut at 64 KiB, a tool title at 400 characters, and a session's stored feed ends the session with an error at 64 MiB. The `[agent]` table of `agents.toml` sets how agents are run:

```toml
[agent]
sandbox = "bwrap"                 # or "none": no sandbox, with a warning in every session
opencode = "/abs/path/opencode"   # optional; default: found on PATH when the daemon starts
claude = "/abs/path/claude-agent-acp"
agilo = "/abs/path/cerbo-agilo"     # optional; default: beside cerboid, else on PATH
codex = "/abs/path/codex-acp"     # optional; default: found on PATH
antigravity = "/abs/path/agy"     # optional; default: found on PATH, run as `agy acp`
```

`bwrap` is taken from the absolute path in the environment variable `CERBO_BWRAP` (the Nix package sets it), never from `PATH`. If it is missing or a test sandbox cannot start (for example user namespaces are disabled), sessions are refused with the reason; they are never started unsandboxed unless `sandbox = "none"` is set. `CERBO_BIN` names the `cerbo` binary the agent runs as its MCP server (default: `cerbo` beside `cerboid`).

**The session socket.** For each agent session the daemon listens on `$XDG_RUNTIME_DIR/cerbo/sessions/<session>/agent.sock` (directory mode 0700, socket 0600), binds it into the sandbox and removes it when the session ends. Every connection on it is an agent connection bound to the session's vault, whatever its hello says: it cannot pose as the app or the CLI, answer approvals or send administration lines. The agent's `cerbo mcp` finds it through `CERBO_SOCKET`. An agent reaches the vault only through it, so the level of the vault applies to everything it changes; the page changes it makes are also entered into the session's feed. The agent's own tool requests are mapped to the same level: under `read` and `approve` each asks a person (see `cerbo approvals`), under `auto` every one is allowed without asking: every shell command, ssh included, the web, the tools of your own MCP servers and anything not recognised. Only the allow-once and reject-once answers are ever given; an "always" choice is never made for you.

**What this protects, and what it does not.** For agent sessions started by the daemon the sandbox is the boundary: the vault is read-only inside it, the agent's own home holds nothing of yours but its login (imported into its own OpenCode store for OpenCode 2, or its provider config with resolved secrets; copied from the credential store for Antigravity) and the read-only shares above, and the daemon's main socket is not in it, so the agent can change the vault only through the session socket and the level. The sandbox shares the host network, which the agent needs for its model API: it can reach the internet and services on `localhost`, and it can send what it has read to them. Nothing here limits the network. Through the shares it can act as you: ssh to your machines with your keys, and use your MCP servers (mail, other vaults through a hub) with their secrets; each such command or call asks you first, so read what a card asks before approving it. With `sandbox = "none"` the agent runs with your rights and nothing is enforced beyond the agent CLI's own settings. The permissions are also not a boundary against a process of your own that you start outside the daemon: it can open the daemon's main socket, or the vault files, and declare itself the app or the CLI, which the level does not limit.

What the daemon does hold an agent connection to: it is bound to the one vault named by `cerbo mcp --vault` and is refused any call that names another vault, sees only that vault in the list of vaults and only that vault's page change events (no approval requests, no vault list changes, no daemon status), and cannot answer approvals, read the change log or stop the daemon.

- `read` - the default for every vault never configured. The agent can only read. Its write tools are not listed, and a write request that arrives anyway is refused with a message saying the vault is read-only; the vault stays unchanged.
- `auto` - the agent's changes apply at once. Each one is appended to the agent change log (time, page, agent name, action) in `agent-changes.jsonl` beside `agents.toml`, readable with `cerbo approvals log`.
- `approve` - each change waits as a pending request showing what will change (for an edit, the difference). It applies only after a person approves it with `cerbo approvals approve` or in the desktop app. A rejection leaves the vault unchanged and tells the agent; so does a timeout. An agent that disconnects while its request waits (for example because it was killed) has the request cancelled, and it is never applied. An approved edit replaces the whole page, so it is only applied when the page is still as it was when the agent read it (its `base_version`; when the agent gave none, when it asked): if the page changed meanwhile, the edit is refused with a conflict message, the agent is told to read the page again, and your own change stays. An agent may have at most 137 requests waiting at once, counted for its session (or, for an agent on the main socket, for its vault) however many connections it opens; further changes are refused at once with a message saying so, until some are answered. The same number caps the tool requests of one session that wait for a person.

An agent deleting a page moves it to the vault trash at every level, so even `auto` cannot destroy a page. Lowering the level while a request waits refuses it when it is approved. Changes you make yourself through the app or `cerbo` are never agent changes and are not limited by the level. No tool reads or changes the level: an agent cannot raise its own access.

## GIT TOOLS

In a git-backed vault (see `cerbo git init` and `cerbo vault clone`) an agent gets git tools, judged by the same level. Git runs in the daemon with the credentials it keeps (the system credential store, or `CERBO_GIT_USERNAME`/`CERBO_GIT_TOKEN` in its environment); the agent never sees them or a remote URL, and no tool takes a remote URL, refspec, branch name or force flag: a call with such an argument is refused as an invalid argument and does nothing. In a vault that is not git-backed no git tool is listed.

- At every level: `git_status` (uncommitted changes as objects, commits ahead of and behind the remote as last fetched, the time of the last fetch), `git_log` (commits with subject, body and parsed `Cerbo-*` trailers, optionally for one object) and `git_show` (one commit with the text diff of each changed page).
- `git_commit` commits every uncommitted change with the subject and trailers Cerbo builds, the agent's body and `Cerbo-Trigger: agent`. At `auto` it commits at once; at `approve` the request shows the full message and the objects, and the commit is made only if the vault still holds exactly those changes.
- `git_sync` fetches, merges and pushes, like `cerbo git sync`; it is refused with uncommitted changes. **At `auto` it pushes without asking**: the merge and the push happen with no approval request, so an agent at `auto` can publish the vault's commits (its own included) to the remote. At `approve` the fetch and merge run at once and the push waits as one pending request listing the commits to push; nothing is pushed until it is approved, and only while the branch still ends at the approved commit (otherwise, or when the remote moved on meanwhile, nothing is pushed and the agent is told to sync again). A sync that stops on conflicts pushes nothing; the agent gets each conflict with its kind and the base, local and remote texts, and people's clients are told too.
- `git_resolve` resolves one of those conflicts with `ours`, `theirs` or, for a text conflict, the merged page text. At `auto` it applies at once; at `approve` each resolution waits, showing the result as a diff against the local side and against the remote side. The merge commit records it as `Cerbo-Resolved: <uuid> <kind> <outcome> by <agent>`.
- No agent tool aborts a sync (`cerbo git abort` and the app do), changes the remote, switches branches, resets or rewrites history. Pushed history is never rewritten: every push is a fast-forward.

Agent commits and merges are visible in history through `Cerbo-Trigger: agent`, `by <agent>` in the `Cerbo-Object` trailers and `Co-authored-by`. An agent with host access could still run the `git` command on the vault folder from outside these tools; vault permission never grants host access.

## HOST ACCESS

By default an agent can touch nothing outside its vault. Host access is a second setting per vault, independent of the level: `off` (default) or `on`, plus a list of allowed paths, each `read` or `write` (`write` includes `read`). Raising the level never turns it on, and turning it on never raises the level. With it `on`, the agent gets three more tools, `host_list`, `host_read` and `host_write`; the daemon does the file operation and judges every call when it arrives, so the sandbox is unchanged and a change to the setting applies to the agent's next call, without ending its session. The agent is also told the allowed paths and their modes in a hidden note before the next message whenever host access is turned on or off, a path is added or removed, or a mode changes.

- A path covered by the list is open within its mode with no question: `read` paths can be listed and read, `write` paths also written. Writing under a `read` path is refused.
- Any other path waits as a pending request showing the path and the action (a write shows how many bytes it creates or replaces) and proceeds only after a person approves it, at every level, `auto` included. An approval covers that one action. A rejection or a timeout leaves the file untouched and tells the agent which of the two happened.
- A path is judged after `..` and symbolic links are resolved, so a link inside an allowed folder that leads elsewhere is the elsewhere. Paths must be absolute. Only UTF-8 text files can be read, in chunks of at most 137 KiB (`next_offset` continues); a write creates or replaces a whole file through a temporary file.
- Never reachable, whatever the list says or a person would approve: the daemon's own config, cache, data and runtime directories, OpenCode's `~/.local/share/opencode/` directory (`auth.json` and `opencode.db`) and Claude Code's login file, the `cerbo.toml`, `vault/`, `trash/` and `.cerbo-import-staging/` of any other vault (and the old `.cerbo/` of one not migrated yet), and `~/.ssh`, `~/.gnupg` and `~/.aws`. The vault itself is not reachable this way either: its files change only through the page tools.
- There is no tool to delete, move or run anything outside the vault.
- Every host action, allowed by the list or not, is entered into `agent-changes.jsonl` with the action (`host_list`, `host_read`, `host_write`), the real path and the outcome: `done`, `failed`, `rejected`, `timed_out`, `cancelled` or `refused`. `cerbo approvals log` shows them.
- Turning host access `off`, or removing or lowering a path, applies at once: the next call asks (or is refused); a request that waits when you tighten it is refused when you approve it.

**This reduces isolation.** With host access `on`, the agent can read and change everything under the `write` paths, and read everything under the `read` paths, without asking; keep the list narrow, and do not list your home folder. What you approve in a card is approved for that single action only.

# SEMANTIC INDEX

Cerbo keeps a derived, per-machine index of each vault's knowledge graph: every object's `meta.ttl` and `annotations.ttl` and the links in its `page.md`. `cerbo page backlinks`, `cerbo sparql`, `cerbo search`, `cerbo similar` and the desktop backlinks panel are answered from it.

- **Location:** `$XDG_CACHE_HOME/cerbo/index/<key>/` (default `~/.cache/cerbo/index/`), where `<key>` is derived from the vault's absolute path. Nothing is written into the vault, so the index is never synced or committed.
- **Built automatically:** the first command that needs it builds it, and it is rebuilt when it is from another Cerbo version or the vault moved. Before every answer it picks up files changed outside Cerbo (git, file sync, an editor). `cerbo index` rebuilds it on request.
- **Safe to delete:** removing the index directory loses nothing; it is rebuilt from the vault files. An interrupted rebuild leaves the previous index working.
- **One process at a time:** an operation holds the index briefly. Another Cerbo process waits up to 5 seconds, then reports "index busy" and exits non-zero. Saving a page never fails because of the index: if it cannot be updated, a warning says so, the index is marked stale, and the next operation rebuilds it. The CLI waits up to 5 seconds before marking it; the desktop app never waits, and its own index worker catches up from the file watcher.
- **Orphans:** indexes of vaults that were moved or deleted stay in the cache until you remove them by hand.

# SEMANTIC SEARCH

`cerbo search`, `cerbo similar` and `cerbo index --embeddings` compare pages by meaning with text embeddings: each page (its title, its types and annotations, and the text of `page.md`) becomes a vector of numbers, and pages with close vectors are about the same thing. A page too long for one vector is split at its headings into sections of up to about 1,600 characters, each with its own vector (short sections are merged with a neighbour); `search` ranks a page by its best section and names it, `similar` compares whole pages. Only the first 32,768 characters of a page's text are embedded; word search covers all of it.

- **Local only:** embeddings are computed on this machine. Page text is never sent anywhere; the only network access is the one-time model download.
- **Opt-in per vault:** a vault has no embeddings until `cerbo index --embeddings` runs on it. Until then `search --mode meaning` and `similar` fail and say so, and `search` in its default `hybrid` mode ranks by words alone, with a note on stderr. Embeddings are stored with the semantic index in the user cache, never in the vault, and survive `cerbo index`.
- **Pinned model:** Cerbo uses `intfloat/multilingual-e5-small` (384 dimensions, 512-token window; English, Chinese, Hindi, Spanish, French and about 100 other languages) at one fixed revision, with the SHA-256 checksum of every file built in. Every machine running the same Cerbo release uses byte-identical model files.
- **Download on first use:** the first command that needs the model downloads its files (about 490 MB) from Hugging Face into `$XDG_CACHE_HOME/cerbo/models/<revision>/`, with progress on stderr, and later commands reuse them. Each file is checked before use. A downloaded or cached file whose checksum differs is deleted and the command fails naming the file; run the command again to download it anew.
- **`CERBO_MODEL_DIR`:** when set, the model files are read from that directory instead (laid out as in the model repository: `onnx/model.onnx`, `onnx/tokenizer.json`, `onnx/config.json`, `onnx/special_tokens_map.json` and `onnx/tokenizer_config.json`). They are checked against the pinned checksums, nothing is downloaded, and a mismatching file fails the command with its name (it is not deleted). Use this for machines without network access.
- **Offline:** once the model is cached (or `CERBO_MODEL_DIR` is set), all three commands work without a network. If the model is neither cached nor downloadable, the command fails with "embedding model unavailable".
- **ONNX Runtime:** the model runs through ONNX Runtime 1.24 or newer, loaded from `ORT_DYLIB_PATH`; the packaged `cerbo` sets it.
- **When the model runs:** saving a page never runs it. `search` and `similar` first embed the pages whose content changed since their last embedding; a command that needs no new vector (for example `similar` when nothing changed) does not load the model.
- **Similarity links:** after embeddings are refreshed, each page is linked with `cerbo:similarTo` to up to 5 pages whose similarity stands out from the vault's usual score between unrelated pages: at least μ + 3σ, where μ and σ are the mean and standard deviation of the scores of up to 2,000 page pairs sampled (with a fixed seed) from the vault's own vectors. A vault with fewer than 20 pages gets no links. The statistics are kept in the index state and taken again when a refresh changes vectors; when the threshold moves by more than 0.01, or the vault crosses 20 pages, every link is made again, in the index graph `cerbo://<vault>/graphs/similarity`. Each link also has a `cerbo:Similarity` node with `cerbo:source`, `cerbo:target` and `cerbo:score` (an `xsd:decimal`). These links exist only in the index; no vault file contains them. Query them with `cerbo sparql`.

# OPTIONS

Global options available for all commands:

- `-h, --help` - Print help information
- `-V, --version` - Print version information

Command-specific options are listed under each command in the COMMANDS section.

JSON output mode (`--json`): Most commands support a `--json` flag that outputs results in JSON format instead of human-readable text. This is useful for scripting and integration with other tools.

# STORAGE

Cerbo uses a **UUID-based storage model**: every object (page, memory, database, canvas, view, ontology, attachment) is a folder named by its UUID. A vault is a plain folder whose files are meant to be read on a forge and kept in git; there is no hidden `.cerbo/` folder (a vault that still has one needs `cerbo migrate`).

## Directory Structure

```
<vault-path>/
  +-- cerbo.toml              # The vault's id and its [prefixes.*] (see VAULT IDENTITY)
  +-- vault/
  |   +-- <uuid>/
  |       +-- page.md         # Markdown content (for pages)
  |       +-- meta.ttl        # RDF metadata (Turtle format)
  |       +-- annotations.ttl # HackMD-style annotations
  |       +-- view.toml       # The tree of a view (views only); the folder layout for "All notes"
  |       +-- ontology.ttl    # The vocabulary (ontologies only)
  |       +-- schema.toml     # Tables and columns (databases only)
  |       +-- tables/<name>.csv  # One file per table (databases only)
  |       +-- canvas.json     # The board (canvases only)
  +-- trash/
  |   +-- <timestamp>-<uuid>/ # One folder per deletion, committed
  +-- README.md               # Your text + Cerbo block: the pages by folder
  +-- AGENTS.md               # Your text + Cerbo block: guide for agents
  +-- .gitignore              # /cerbo/
  +-- cerbo/                  # Symlink tree by title (cerbo symlink), local only
```

`cerbo.toml` is the vault's one file:

```
id = "b2c3bff2-312f-4636-b26b-ff2d8352b55c"

[prefixes.schema]
namespace = "https://schema.org/"
ontology = "<uuid>"
```

Its presence makes a folder a vault. Cerbo rewrites it atomically and keeps keys it does not know. `README.md` and `AGENTS.md` are described under GUIDE FILES; they are not objects. `vault/`, `trash/`, `cerbo.toml` and the guide files are all meant to be committed (the sidebar layout is the "All notes" view object in `vault/`, see `folder`); only the `cerbo/` symlink tree is git-ignored.

Settings that belong to the machine, not the vault, live in `$XDG_CONFIG_HOME/cerbo/`: `vaults.toml` (vaults registered by hand), `vaults.auto.toml` (auto-registered vaults, see VAULT AUTO-DISCOVERY) and `ui.toml` (UI settings).

Derived data is kept outside the vault, in the user cache: the semantic index (with the vault's embeddings) lives in `$XDG_CACHE_HOME/cerbo/index/` (see SEMANTIC INDEX), the embedding model in `$XDG_CACHE_HOME/cerbo/models/` (see SEMANTIC SEARCH), the application state (active vault, last open page) in `$XDG_CACHE_HOME/cerbo/state.toml`, and the lock a running desktop app holds in `$XDG_CACHE_HOME/cerbo/desktop.lock`.

## Vault Storage

Cerbo keeps the vaults it places itself in one folder per machine, the vault storage: `$XDG_DATA_HOME/cerbo/vaults/` (`~/.local/share/cerbo/vaults/` when `XDG_DATA_HOME` is unset) on Linux, the platform data folder on macOS and Windows, and the app's private storage on Android. To use another folder, set `vaults_dir` in `storage.toml` in Cerbo's config folder (a leading `~` is the home folder; the path must be absolute):

```
vaults_dir = "~/vaults"
```

A `storage.toml` that does not parse is an error naming the file. The folder is created on first use. Each vault in it is in `<storage>/<slug>.cerbo/` (see **Vault Folder Names**); a second vault with the same slug gets `<slug>-2.cerbo/`, then `-3`, so two vaults with one name never collide. The vault's name for people is its registry name. `cerbo vault create NAME` and `cerbo vault clone URL` without a path put the vault there; an explicit path still works (a vault that is a submodule of a code project stays where it is). `cerbo vault move VAULT` moves a registered vault into storage, and `cerbo vault path VAULT` prints where a vault is.

Earlier builds named the folders in storage by the vault id. Every `cerbo` command (but `cerbo daemon`), the daemon when it starts and the desktop app rename such a registered folder to `<slug of its registry name>.cerbo`, keeping its id, files and git history, and say `renamed the vault folder <old> -> <new>`. Paths kept elsewhere (shell aliases, editor projects) that point at the old folder need updating.

## Vault Folder Names

Every vault folder is named `<slug>.cerbo`, and its git repository on a forge should be named `<slug>.cerbo.git`, so `git clone` of it gives a folder Cerbo accepts. The slug is the vault's name in lower case, with every run of characters that are not letters or digits (of any script) replaced by one `-` and none at either end: `My Notes` becomes `my-notes.cerbo`, `Мои заметки` becomes `мои-заметки.cerbo`. A name without letters or digits is refused.

A vault folder whose name does not end in `.cerbo` is not opened, registered or served: commands run in it, or on it as a registered vault, fail with `the vault folder <path> must end in .cerbo; rename it with cerbo vault move <path> <new path>`, and the desktop app asks to rename it before it opens. The exception is a vault inside another git repository (a submodule of a code project, a repository nested in another, or a folder an outer repository tracks): renaming its folder would change that repository, which Cerbo never does, so it keeps its name. `cerbo vault rename` renames a vault together with its folder (see **vault**).

## Vault Identity

Every vault carries its id as `id` in its `cerbo.toml`, at the vault root:

```
id = "b2c3bff2-312f-4636-b26b-ff2d8352b55c"
```

The id travels with the vault's files, so a vault synced to another machine (for example with git) has the same id there. `cerbo init` writes the file and never changes an existing one. The file is rewritten atomically, keeps keys Cerbo does not know, and a file that does not parse or has no `id` is an error naming it. Registering a vault (`cerbo vault add`, or auto-registration from the current directory) uses the id in the file; a vault with `vault/` but no `cerbo.toml` gets it written: its registry id when the folder is already registered, otherwise a new one. Listing vaults writes the file for registered vaults that lack it, and when the file names another id, the registry follows the file. Keep the file under version control.

Two registered folders cannot share an id: registering a copy of a registered vault fails and names both folders. To make a copy a separate vault, replace the `id` in its `cerbo.toml` with a fresh UUID (for example from `uuidgen`) before registering it.

## Object Types

Each object's `meta.ttl` records its type as `rdf:type` with a class (`schema:` is `https://schema.org/`). The JSON name of each type (in `objectType` fields) is in brackets; a type is *diffable* when its files are text, so Cerbo can show what a change did to them:

- **Note** (`Note`, `schema:NoteDigitalDocument`) - A Markdown page in `page.md`; the default for pages people make. Diffable.
- **Memory** (`Memory`, `cerbo:AgentMemory`) - What an agent remembers about the vault, in `page.md`. Diffable.
- **Database** (`Database`, `schema:Dataset`) - Tables of rows: `schema.toml` and `tables/<name>.csv`. Diffable.
- **Ontology** (`Ontology`, `schema:DefinedTermSet`) - An ontology in `ontology.ttl` (Schema.org and FOAF bundled by default). Diffable.
- **View** (`View`, `schema:ItemList`) - A sidebar tree over the vault's objects, in `view.toml`. Diffable.
- **Canvas** (`Canvas`, `cerbo:Canvas`) - A board of cards and edges, in `canvas.json`. Diffable.
- **Attachment** (`Attachment`, `schema:MediaObject`) - An attached file; the MIME type is in `schema:encodingFormat`. Not diffable.

The title is `schema:name`; dates are `schema:dateCreated` and `schema:dateModified`. Further `rdf:type` values are ignored. An object carrying two or more of the classes above is refused with an error naming its UUID. The older JSON names `Product` and `Source`, and the class `schema:WebPage` of the read-only web pages older versions imported, read as a Note.

## Links and Annotations

Cerbo names things with `cerbo:` URIs whose authority (the part after `cerbo://`) is a vault id or `system`:

- `cerbo:///<uuid>` - an object of this vault (empty authority). The only form written into a vault's files: links in `page.md`, subjects in `meta.ttl` and `annotations.ttl`, namespaces in the `[prefixes.*]` of `cerbo.toml`. A copied vault therefore stays self-consistent.
- `cerbo://<vault>/<uuid>` - an object, absolute: how the semantic index, `cerbo sparql`, backlinks and the MCP tools name it. `<vault>` is the id in `cerbo.toml` (see VAULT IDENTITY). Saving a page rewrites links of the form `cerbo://<this vault>/<uuid>` to `cerbo:///<uuid>`; links to another vault are kept (the desktop app shows them but cannot open them yet).
- `cerbo://<vault>/<uuid>#<Term>` - a term of a vocabulary owned by the vault (`cerbo:///<uuid>#<Term>` in its files).
- `cerbo://system/ontology/<name>` - Cerbo's own vocabulary, the `cerbo:` prefix.
- `cerbo://system/guide/<topic>` - the MCP guide resources.

The forms `cerbo://<uuid>` and `cerbo://objects/<uuid>` of older versions are not links; re-import such a vault with `cerbo import-vault`.

Links between objects are written `[text](cerbo:///<uuid>)`. A link lives only in the linking page's `page.md`; there is no backlink file. Backlinks are derived from the links in the semantic index (`cerbo page backlinks`). A link to an object that does not exist is reported as broken when the page is saved, and the save still succeeds; no object is created for it.

Annotations use HackMD syntax: `[Text]{prefix:Type}`. The prefix is resolved with the `[prefixes.*]` tables of the vault's own `cerbo.toml`, which map each prefix to a namespace IRI (and optionally the ontology object documenting it); the type becomes the namespace IRI followed by `Type`. The prefixes `schema`, `foaf`, `dcterms`, `skos`, `rdf`, `rdfs`, `owl` and `xsd` are built in and need no entry; a map entry for one of them takes precedence. An annotation with an unknown prefix is kept with `cerbo:unresolvedType "prefix:Type"` and a warning.

`annotations.ttl` is rewritten whenever the page is saved (`cerbo page write` or the desktop editor) and by `cerbo index`; a page saved without annotations keeps no `schema:mentions`. Each annotation is stored in `annotations.ttl` as an entity the page mentions: `<page> schema:mentions [ a <type IRI> ; schema:name "Text" ; cerbo:position "line:column" ]`.

Example: `[Alice]{foaf:Person}` - the page mentions a `http://xmlns.com/foaf/0.1/Person` named "Alice"

# EXAMPLES

List the pages linking to a page, as JSON:
```
cerbo page backlinks <UUID> --json
```

Create the vault "My Notes" in `./my-notes.cerbo/`:
```
cerbo init "My Notes"
```

Rename a vault, and its folder with it:
```
cerbo vault rename Braindump "Second Brain"
```

List all registered vaults:
```
cerbo vault list
```

Create a vault in the vault storage, and print its folder:
```
cerbo vault create Braindump
cerbo vault path Braindump
```

Clone a vault repository into the vault storage, or move a vault there:
```
cerbo vault clone https://forge.example/antono/braindump.cerbo.git
cerbo vault move Braindump
```

Promote an auto-registered vault to the manual registry:
```
cerbo vault approve <ID>
```

Create a new page:
```
cerbo page create "My First Page"
```

Read a page by UUID (output as JSON):
```
cerbo page read 550e8400-e29b-41d4-a716-446655440000 --json
```

Import an ontology and register its annotation prefix:
```
cerbo import-ontology https://example.org/vocab.ttl --prefix ex --namespace https://example.org/vocab#
```

Preview, then import an Obsidian vault into a registered vault:
```
cerbo import-vault ~/Notes --dry-run
cerbo import-vault ~/Notes --vault 3f2a
```

Import a Tolaria vault into a new vault:
```
cerbo import-vault ~/Sync/Tolaria/Braindump --new ~/cerbo/braindump.cerbo --name Braindump
```

Show configuration info:
```
cerbo info
```

Rebuild metadata and the semantic index for all pages in current vault:
```
cerbo index
```

Rebuild metadata for a single page (incremental):
```
cerbo index --page 550e8400-e29b-41d4-a716-446655440000
```

Index a vault from outside its directory:
```
cerbo index --vault /path/to/my/vault
```

Get indexing statistics as JSON:
```
cerbo index --json
```

List every page title with SPARQL:
```
cerbo sparql 'SELECT ?title WHERE { ?page schema:name ?title } ORDER BY ?title'
```

Ask whether any page mentions a place, from a file or stdin, as JSON:
```
cerbo sparql --file places.rq
echo 'ASK { ?page schema:mentions ?x . ?x a schema:Place }' | cerbo sparql --json -
```

Embed the vault's pages (downloads the model on first use), then search by meaning:
```
cerbo index --embeddings
cerbo search "поездка в Берлин"
cerbo search "city" --annotated schema:Place --limit 5 --json
```

Find pages similar to a page, using a model copied to this machine and no network:
```
CERBO_MODEL_DIR=/srv/models/multilingual-e5-small cerbo similar 550e8400-e29b-41d4-a716-446655440000
```

List similar pages with SPARQL:
```
cerbo sparql 'SELECT ?a ?b WHERE { ?a cerbo:similarTo ?b }'
```

Build symlink tree:
```
cerbo symlink
```

## Organise pages into folders

```
cerbo page move <uuid> notes/rust          # the page now lives in notes/rust
cerbo page list                            # <uuid>: Ownership [notes/rust]
cerbo folder rename notes archive          # every page under notes/ moves under archive/
cerbo page move <uuid> --root              # back to the root
cerbo symlink                              # the tree follows: cerbo/archive/rust/ownership.md
cerbo folder create inbox                  # an empty folder that stays until deleted
cerbo folder order --root inbox archive    # inbox first, then archive, then the rest
cerbo folder list                          # the tree as the sidebar shows it
```

# SEE ALSO

- Project repository: https://github.com/antono/cerbo
- Tauri framework: https://tauri.app/
- Schema.org: https://schema.org/
- FOAF ontology: http://xmlns.com/foaf/spec/
- HackMD annotation syntax: https://hackmd.io/@docs/hackmd-syntax
