---
name: cerbo-cli
description: "Use when the user wants to work with a Cerbo vault from the terminal: create or register a vault, create/read/write/delete pages, link and annotate pages, find backlinks, query the knowledge graph with SPARQL, search pages by meaning, rebuild the index, import an ontology or an Obsidian/Tolaria vault, or build the symlink tree. Examples: \"Create a page about X\", \"Import my Obsidian vault\", \"Which pages link here?\", \"Find notes about Berlin\", \"Reindex the vault\""
---

# Cerbo CLI

`cerbo` is a local-first markdown wiki for humans and agents. Every page is an
object stored by UUID under `<vault>/vault/<uuid>/` (`page.md`,
`meta.ttl`, `annotations.ttl`). The vault root also holds `cerbo.toml` (the
vault id and `[prefixes.*]`), `trash/`, and the guide files
`README.md` and `AGENTS.md` (Cerbo rewrites only the text between their
`<!-- cerbo:begin -->` and `<!-- cerbo:end -->` markers). Pages link to each other with `cerbo:///<uuid>`
(three slashes: this vault) and annotate text with HackMD syntax `[Text]{prefix:Type}` (for example
`[Alice]{foaf:Person}`, `[Berlin]{schema:Place}`).

The complete reference is `man cerbo`, written in
[cli/man/cerbo.md](../../../cli/man/cerbo.md). `cerbo <command> --help` is
accurate for every flag. A shorter tour is [docs/cli.md](../../../docs/cli.md).

## Running the binary

Inside this repository there is usually no `cerbo` on `PATH`. Pick one:

```bash
nix build .#cerbo && ./result/bin/cerbo --help      # packaged binary (sets ORT_DYLIB_PATH for search)
devenv shell -- cargo run -p cerbo -- --help  # from source, inside the dev shell
```

Below, `cerbo …` stands for whichever of these you use.

## How a vault is found

Commands walk up from the current directory to a folder holding
`cerbo.toml`, like Git. A folder with the old `.cerbo/` layout stops the walk
and every command except `cerbo migrate` fails there: run `cerbo migrate`
once (ask the user first, it moves every object folder). Run commands from inside the vault and `--vault` is never needed.
Resolution order for `page`, `folder`, `view`, `resolve`, `import-ontology`
and `git`: `--vault` flag, vault around the cwd, `cerbo vault active`, the
single registered vault, else an error. `index`, `sparql`, `search`, `similar`
and `symlink` use `--vault <PATH>` or the vault around the cwd only. An
unregistered vault around the cwd is auto-registered silently and shows as
`(auto)` in `cerbo vault list` (not a vault under a temporary folder, and not
a copy of a registered vault, which gets a warning instead).

A vault folder is always named `<slug>.cerbo` (`My Notes` → `my-notes.cerbo`),
and its git repository `<slug>.cerbo.git`. A vault whose folder lacks the
suffix is not opened or registered: rename it with `cerbo vault move <PATH>
<NEW>.cerbo` (ask the user first). Vaults inside another repository
(submodules) are exempt.

## Command reference

| Command | What it does |
| --- | --- |
| `cerbo init <NAME>` | Create the vault folder `./<slug>.cerbo` (`My Notes` → `my-notes.cerbo`) with `cerbo.toml`, `vault/`, `trash/`, `README.md` and `AGENTS.md`, bundle Schema.org and FOAF, add `/cerbo/` to `.gitignore`. `cerbo init` without a name, inside a vault, only adds what is missing |
| `cerbo migrate [PATH] [--git]` | Convert an old `.cerbo/` vault to the flat layout (resumable; `Nothing to migrate` on a flat vault); `--git` commits the old state first and the migration after, creating the vault's repository if needed |
| `cerbo git init [--remote URL]` | Make the vault folder its own git repository on `main` and commit the vault data (other root files stay out); fails, changing nothing, when already a repo or when a repository around it tracks the vault. On a registered vault that is an uninitialised submodule it fetches only that submodule |
| `cerbo git status [--json]` | Uncommitted changes as objects: kind, title, uuid and changes (`created`, `edited`, `renamed` with the old title, `moved`, `retyped`, `annotated`, `trashed`, `restored`, `deleted`); root files by path; other files listed as not vault data; the `origin` URL without any user name or token. Reads only |
| `cerbo git commit [-m BODY] [--json]` | Commit every uncommitted change to vault data; Cerbo writes the subject and the `Cerbo-*` trailers, `BODY` is only the body (lines starting with `Cerbo-` or `Co-authored-by:` are dropped). Agents that wrote to an object are named with `by` and `Co-authored-by`. `Nothing to commit` makes no commit. Needs a git identity (`user.name`/`user.email`, or `[user]` in Cerbo's `git.toml`) |
| `cerbo git log [--object UUID] [--limit N] [--json]` | History newest first with each commit's subject, body and parsed trailers (objects with kind, uuid, changes, title, old title, agents); `--object` keeps only commits that changed that object. Reads only |
| `cerbo git sync [--json]` | Fetch `origin`, merge (fast-forward when possible; `meta.ttl`/`annotations.ttl` merged as triples) and push, retrying once when the remote moved; never forces. Refused with uncommitted changes (commit first). On conflicts it stops (exit 1), lists each object with its kind (`text`, `title`, `property`, `deleted`) and keeps the state in `cerbo-sync.toml` in the git directory; commit is refused until it is resolved or aborted |
| `cerbo git resolve <UUID> ours\|theirs [--kind KIND]`, `cerbo git resolve <UUID> --content FILE` | Resolve a stopped sync's conflict on an object: keep this machine's side, take the remote's, or give new page text (text conflicts only). The last resolution finishes the sync (merge commit with `Cerbo-Resolved` trailers, push) |
| `cerbo git abort [--json]` | Undo a sync that stopped on conflicts (or failed half-way while updating files): working tree and branch go back to how they were before sync started; commits made by others meanwhile are kept |
| `cerbo git merge-ttl <BASE> <OURS> <THEIRS>` | Git merge driver for Cerbo's Turtle files (`git config merge.cerbo-ttl.driver "cerbo git merge-ttl %O %A %B"`); exit 0 clean, 1 conflict, 2 unreadable |
| `cerbo git logout <HOST> [--json]` | Forget the user name and token stored for a git host (`forge.example`); the next push or fetch asks again. Tokens live in the system credential store only; headless runs give them with `CERBO_GIT_USERNAME` and `CERBO_GIT_TOKEN`. Never put a token in a remote URL |
| `cerbo vault list\|add\|remove\|active\|approve` | Manage the vault registry (`add <NAME> <PATH>`; `active` and `approve` take a vault ID, `active` only a vault registered by hand; `remove` takes an ID, name or path, or `--missing`) |
| `cerbo vault agent <VAULT> [read\|auto\|approve]`, `host on\|off`, `host-path add\|remove <PATH> [--write]` | Print or set what agents may do in a vault, and their access to files outside it |
| `cerbo vault create <NAME> [--path PATH]` | Create a new vault with a new id and register it under `NAME`: in the vault storage, `<storage>/<slug>.cerbo/` (`-2`, `-3`… when taken; `~/.local/share/cerbo/vaults/` unless `vaults_dir` in `storage.toml` says otherwise), or in `PATH` (missing or empty, ending in `.cerbo`). Prints `<id>: <name>` |
| `cerbo vault clone <URL> [PATH] [--name NAME]` | Clone a vault repository (https or a local path) into a missing or empty folder, or without `PATH` into `<storage>/<slug>.cerbo/` (name: the URL's last segment without `.git` and `.cerbo`); a `PATH` must end in `.cerbo`. A repository not named `<slug>.cerbo.git` is cloned with a warning to rename it. It downloads its LFS attachments and registers it with the id from its `cerbo.toml`. An empty repository becomes a new, uncommitted vault; a repository without `cerbo.toml` or a vault already registered is refused and the folder left as it was (nothing is left in storage); an old-layout clone is kept and needs `cerbo migrate --git <PATH>` |
| `cerbo vault move <VAULT> [PATH]` | Move a registered vault (id, name or path) with its git repository to `PATH` (ending in `.cerbo`) or into `<storage>/<slug>.cerbo/` and update the registry; a folder that is not registered yet (one without `.cerbo`) is registered and moved. Refused for a vault inside another repository (submodule), a non-empty `PATH`, a sync stopped on conflicts, or an agent session / pending approval on it. Interrupted? Run it again to finish |
| `cerbo vault rename <VAULT> <NAME>` | Rename a vault: its name, its README heading and its folder (`<new slug>.cerbo`); a vault inside another repository keeps its folder |
| `cerbo vault path <VAULT>` | Print a registered vault's folder |
| `cerbo page list` | Header line, then `<uuid>: <title> [<virtual path>]` per page (`--json`: `uuid`, `title`, `virtualPath` or null). Only pages: ontologies, databases, views, canvases, attachments and memories are not listed |
| `cerbo page create <TITLE>` | New page; prints `Created page with UUID: <uuid>` |
| `cerbo page read <UUID>` | Print the page's markdown |
| `cerbo page write <UUID> <CONTENT>` | Replace the **whole** page content; links and annotations are re-extracted |
| `cerbo page delete <UUID>` | Move the page to `trash/<timestamp>-<uuid>/` (nothing is erased) |
| `cerbo page backlinks <UUID>` | Pages and views linking to the object, `<uuid>: <title>` per line (a view is marked `(view)`) |
| `cerbo page move <UUID> <PATH>` / `--root` | Set the page's folder in the virtual tree (`notes/rust`), or clear it; exactly one of the two |
| `cerbo folder rename <OLD> <NEW>` | Move every page whose path is `OLD` or under `OLD/` to `NEW`; `0 pages` is not an error |
| `cerbo folder list` | The tree in sidebar order: `name/` folders, `Title  <uuid>` pages, two spaces per level |
| `cerbo folder create <PATH>` / `delete <PATH>` | Pin an empty folder that stays until deleted / delete an empty folder (no objects in it) |
| `cerbo folder order <FOLDER>` / `--root` `<ENTRY>...` | Set the sidebar order of a folder's children; an entry is a page UUID or a child folder name |
| `cerbo view list` / `show <UUID>` | List the vault's views / print one view's tree (pages looked up, queries run) |
| `cerbo view create <TITLE> [--tree FILE\|-]` | Create a view from a JSON array of `folder`, `page` and `query` nodes: an alternative sidebar tree, pages are not moved |
| `cerbo view set <UUID> [--title T] [--tree FILE\|-]` / `delete <UUID>` | Replace a view's tree and/or title / move the view to the trash |
| `cerbo resolve <UUID>` | UUID to filesystem path of the object directory |
| `cerbo info` | Config dir, cache dir, registered vaults |
| `cerbo import-ontology <URL> [--prefix p --namespace IRI]` | An Ontology object; with both flags, registers prefix `p` for annotations |
| `cerbo import-vault <DIR> [--from obsidian\|tolaria] [--vault ID \| --new PATH [--name N]] [--force] [--dry-run]` | Import an Obsidian or Tolaria vault as pages; the source folder is only read |
| `cerbo index [--vault ID\|PATH] [--page UUID] [--embeddings]` | Rebuild `annotations.ttl` and the semantic index, report broken links; `--embeddings` also computes vectors for search |
| `cerbo sparql '<QUERY>'` / `--file q.rq` / `-` | Read-only SPARQL 1.1 against the vault's graph |
| `cerbo search "<TEXT>" [--mode hybrid\|meaning\|words]` | Pages for the text, by words and meaning (default `hybrid`), any language |
| `cerbo similar <UUID>` | Pages closest in meaning to a page |
| `cerbo symlink` | Rebuild `<vault>/cerbo/<slug>.md` symlinks into the object store |
| `cerbo daemon start\|stop\|status`, `cerbo mcp`, `cerbo agent`, `cerbo approvals` | The daemon, the MCP server for agents, agent runs and the approval queue: see `man cerbo` |

Every command above except `git merge-ttl` takes `--json`. `search`, `similar` take `--limit N`,
`--type prefix:Class`, `--annotated prefix:Type` (repeatable).
`search --mode words` needs no embeddings, and a text in double quotes is an
exact string; `hybrid` falls back to words, with a note on stderr, until
`cerbo index --embeddings` has run. `--json` hits may carry `section` and
`matched`.

## Rules for agents

- **Prefer `--json`** when you will parse the output. stdout holds only the
  result; progress and warnings (index build, broken links) go to stderr.
- **`page write` replaces the whole page.** Read the page first, edit the text,
  write it back. There is no append or patch.
- **Keep links as `cerbo:///<uuid>`.** Get a UUID from `page create`, `page list`
  or `cerbo search`; never invent one. A link to a missing object is saved but
  reported as broken on stderr.
- **Deleting is safe but not an undo.** `page delete` moves the directory to
  `trash/`; recover it from the desktop app's Trash view, with the MCP tool
  `page_restore`, or by moving the directory back to `vault/<uuid>/`.
- **Semantic search is opt-in and heavy.** The first `cerbo index --embeddings`
  (or the first `search`/`similar`) downloads a 490 MB model into
  `$XDG_CACHE_HOME/cerbo/models/`. Ask the user before triggering that in a
  fresh environment. Offline machines set `CERBO_MODEL_DIR` to a local copy.
- **The index lives in the user cache**, `$XDG_CACHE_HOME/cerbo/index/`, never
  in the vault. It refreshes itself before each answer, so no `cerbo index` is
  needed after `git pull`. Run a full `cerbo index` after editing `page.md`
  files by hand, bulk imports, or a crash.
- **"index busy"** means another Cerbo process (usually the desktop app) held
  the index for more than 5 seconds. Retry, or close the app.
- **SPARQL is read-only.** `INSERT`/`DELETE`/`LOAD` are refused; change data
  through `page write`.
- **Folders are paths, not objects.** `page move` and `folder rename` only
  rewrite `cerbo:virtualPath` in `meta.ttl`; a folder exists while an object is in
  it, or while it is pinned with `folder create`. Pins and the sidebar order
  live in the "All notes" default view object (`vault/<uuid>/view.toml`,
  uuid derived from the vault id), written on the first folder change. Paths are `a/b/c` with no leading or trailing slash and no `.`/`..`.
  Moving two pages with the same slug into one folder is allowed but makes
  `cerbo symlink` refuse until one slug or path changes.
- **Don't edit `meta.ttl` / `annotations.ttl` by hand.** They are regenerated
  on save and by `cerbo index`.
- **Don't edit the Cerbo blocks of `README.md` / `AGENTS.md`.** Cerbo rewrites
  the text between the markers; text outside them is yours and kept as is.
- **Git through `cerbo mcp` follows the vault's agent level.** An agent connected
  through `cerbo mcp` gets `git_status`, `git_log` and `git_show` at any level
  in a git-backed vault; `git_commit`, `git_sync` and `git_resolve` only at
  `auto` or `approve`. At `auto`, `git_sync` pushes without asking; at
  `approve` it asks once before the push and each `git_resolve` waits for
  approval. No agent tool aborts a sync or takes a URL, branch or force flag.
- A non-zero exit code means the command did not succeed. Some commands
  still print their normal result then (`daemon status` when no daemon runs,
  a `git sync` that stopped on conflicts). Do not expect every error to be
  JSON with `--json`: read both stdout and stderr.

## Workflows

### New vault and first page

```bash
cerbo init Notes && cd notes.cerbo
cerbo page create "Trip to Berlin" --json          # {"uuid":"<A>"}
cerbo page create "Alice" --json                   # {"uuid":"<B>"}
cerbo page write <A> "# Trip to Berlin

Went with [Alice](cerbo:///<B>) to [Berlin]{schema:Place} in May."
cerbo page backlinks <B>                           # <A>: Trip to Berlin
cerbo page move <A> travel/2026                    # folder in the tree; Moved <A> to travel/2026
cerbo symlink                                      # notes.cerbo/cerbo/travel/2026/trip-to-berlin.md -> ../../../vault/<A>/page.md
```

### Edit an existing page

```bash
cerbo page read <UUID> > /tmp/page.md     # or: cerbo page read <UUID> --json | jq -r .content
# edit /tmp/page.md
cerbo page write <UUID> "$(cat /tmp/page.md)"
```

### Find things

```bash
cerbo page list --json | jq '.[] | select(.title | test("berlin"; "i"))'
cerbo sparql 'SELECT ?page ?title WHERE { ?page a schema:NoteDigitalDocument ; schema:name ?title } ORDER BY ?title'
cerbo sparql 'SELECT ?page WHERE { ?page schema:mentions ?m . ?m a schema:Place ; schema:name "Berlin" }'
cerbo sparql 'ASK { ?p schema:citation <cerbo://<VAULT>/<UUID>> }'   # graph IRIs are absolute; <VAULT> is the id in cerbo.toml
cerbo index --embeddings                   # once per vault
cerbo search "поездка в Берлин" --limit 5 --json
cerbo search '"ESP32-C3"' --mode words      # an exact string
cerbo search "city" --annotated schema:Place --type schema:NoteDigitalDocument
cerbo similar <UUID>
cerbo sparql 'SELECT ?a ?b WHERE { ?a cerbo:similarTo ?b }'
```

Predeclared SPARQL prefixes: `cerbo:`, `schema:`, `foaf:`, `dcterms:`,
`skos:`, `rdf:`, `rdfs:`, `owl:`, `xsd:` and every prefix registered in the
vault's `cerbo.toml` (`[prefixes.*]`). Links appear as
`<page> schema:citation <target>`; annotations as
`<page> schema:mentions [ a <type> ; schema:name "Text" ]`. Object classes:
`schema:NoteDigitalDocument` (page), `schema:MediaObject` (attachment),
`schema:DefinedTermSet` (ontology), `schema:Dataset` (database),
`schema:ItemList` (view), `cerbo:Canvas` (canvas), `cerbo:AgentMemory`
(memory).

### Custom ontologies

```bash
cerbo import-ontology https://example.org/vocab.ttl --prefix ex --namespace https://example.org/vocab#
cerbo page write <UUID> "[Bob]{ex:Person}"                            # resolves to <https://example.org/vocab#Person>
```

Built-in prefixes (`schema`, `foaf`, `dcterms`, `skos`, `rdf`, `rdfs`, `owl`,
`xsd`) need no registration. An unknown prefix is kept as
`cerbo:unresolvedType` with a warning, not an error.

### Import an Obsidian or Tolaria vault

```bash
cerbo import-vault ~/Notes --dry-run                     # report only: counts, unresolved links, skipped files
cerbo import-vault ~/Notes --vault <ID> --json           # into a registered vault
cerbo import-vault ~/Sync/Tolaria/Braindump --new ~/cerbo/braindump.cerbo --name Braindump
```

- **Always pass `--vault <ID>` or `--new <PATH>`.** Without them the command
  asks on a terminal and fails otherwise ("no target vault: pass --vault <ID>
  or --new <PATH>"); `--vault` and `--new` are exclusive. `--new` needs a
  missing or empty folder whose name ends in `.cerbo` (`.git` alone is fine) and is created only once the
  source has been read.
- Format: `.obsidian/` means Obsidian; `views/*.yml` or `type:` frontmatter
  means Tolaria; otherwise pass `--from obsidian|tolaria`.
- Notes become pages (folder → virtual path, file stem → slug, title from the
  first H1 for Tolaria or the file name for Obsidian). `[[Note|text]]`,
  `![[file]]` and relative Markdown links become `cerbo:///<uuid>` links;
  referenced files become attachments; links inside code are untouched;
  unresolved links stay as written and are reported.
- Frontmatter becomes RDF in the import's namespace `cerbo:///<uuid>#`
  (`type: X` → extra `rdf:type`, `[[wikilink]]` values → relations, others →
  typed literals, `_`-keys dropped). Its prefix is the source folder name,
  slugified (`braindump`, `braindump-2`), registered in the vault's prefix map.
- One import per source folder and vault: a repeat is refused, `--force` makes
  a second copy. The `--json` report has `vault`, `format`, `pages`,
  `attachments`, `relations`, `skipped`, `unreferenced`, `unresolved`,
  `ambiguous`, `renamedSlugs`, `frontmatterErrors`, `warnings`.
- Backlinks and SPARQL see the imported pages right away; no `cerbo index`.

### Maintenance

```bash
cerbo index --json            # e.g. {"pages_processed":137,"links_found":...,"errors":0,...}
cerbo index --page <UUID>     # just one page, right after your own edit
cerbo index --vault /path     # one vault from outside it
```

A `cerbo index` run that exits 0 has fully rebuilt the vault's metadata.

## When something is wrong

| Symptom | Cause / fix |
| --- | --- |
| `not inside a cerbo vault`, `not a cerbo vault (or any parent up to mount point)` | Run from inside the vault, pass `--vault`, or `cerbo vault active <ID>` |
| `Object not found` | Wrong UUID, or the object is in `trash/` |
| `index busy` | Desktop app or another `cerbo` holds the index; retry |
| `run cerbo index --embeddings` on `search`/`similar` | The vault has no embeddings yet |
| `embedding model unavailable` | No network and no cached model; set `CERBO_MODEL_DIR` |
| Broken link warning on `page write` | The target UUID does not exist; the page was still saved |
| `cerbo symlink` skips an object | Only notes with a `page.md` are linked |
| `Cannot specify both --vault and --page` | Pick one for `cerbo index` |
| `no target vault: pass --vault <ID> or --new <PATH>` | `import-vault` without a terminal; pass a target |
| `cannot detect vault format` | Pass `--from obsidian` or `--from tolaria` to `import-vault` |
| `… was already imported into this vault on <date>` | Expected; `--force` imports a second copy |

Changing the CLI? Update `cli/man/cerbo.md` in the same change (`cerbo.1` is
generated at build time into cargo's `OUT_DIR` and not committed).
