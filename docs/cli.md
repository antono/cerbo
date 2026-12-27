# Command line: `cerbo`

The `cerbo` binary works on vaults from the terminal and from scripts: it is
what the desktop app's launcher and CI use too. This page is a tour; the
complete reference with every flag is the man page, `man cerbo`, whose source
is [cli/man/cerbo.md](../cli/man/cerbo.md).

Commands find the vault Git-style, by walking up from the current directory
to a folder holding `cerbo.toml`, so `--vault` is rarely needed. `page`,
`folder`, `view`, `resolve`, `import-ontology` and `git` fall back to the
active vault, or to the only registered one; `index`, `sparql`, `search`,
`similar` and `symlink` take `--vault <PATH>` or the current directory only.
Most commands take `--json` for machine-readable output.

## Create a vault

```bash
cerbo init "My Notes"     # a new vault in ./my-notes.cerbo
cd my-notes.cerbo
```

Creates the folder `my-notes.cerbo` with `cerbo.toml`, `vault/`, `trash/`,
`README.md` and `AGENTS.md` in it, bundles the Schema.org and FOAF ontologies,
and adds `/cerbo/` to `.gitignore`. Without a name, `cerbo init` brings the
vault around the current directory up to date and creates nothing. A vault made by an older Cerbo, with everything
under `.cerbo/`, is converted once with `cerbo migrate` (`--git` commits the
old state first and the migration after); no other command opens it.

## Pages

```bash
cerbo page create "My First Page"       # prints the new UUID
cerbo page list
cerbo page read  <uuid>
cerbo page write <uuid> "New content"
cerbo page delete <uuid>                # moves the object to trash/
cerbo page backlinks <uuid>             # pages and views linking here (add --json for an array)
cerbo page move <uuid> notes/rust       # put the page in a folder of the virtual tree
cerbo page move <uuid> --root           # back to the root
cerbo folder rename notes archive       # move every page under notes/ to archive/
cerbo folder create inbox               # an empty folder that stays until deleted
cerbo folder order --root inbox <uuid>  # inbox first, then that page, then the rest
cerbo folder list                       # the tree in sidebar order
cerbo folder delete inbox               # only while the folder is empty
cerbo view create "Berlin trip" --tree tree.json   # an alternative sidebar tree of any objects; they stay where they are
cerbo view show <uuid>                  # the tree with objects looked up and queries run
```

A page's folder is its `cerbo:virtualPath`: it nests the page in the symlink
tree and in the desktop sidebar. A folder exists while an object is in it or
while it is pinned with `folder create`. The order of rows and the pinned
folders live in the "All notes" default view object (`vault/<uuid>/view.toml`,
written on the first folder change and synced with git), shared with the
desktop sidebar. `page list` shows the path after the title, and in `--json` as
`virtualPath` (`null` at the root).

Backlinks are answered from the semantic index in `$XDG_CACHE_HOME/cerbo/index/`.
It is built on first use and picks up pages changed outside Cerbo before every
answer, so no `cerbo index` run is needed after a `git pull` or a sync.

## Query with SPARQL

```bash
cerbo sparql 'SELECT ?title WHERE { ?page schema:name ?title } ORDER BY ?title'
cerbo sparql 'ASK { ?page schema:mentions ?x . ?x a schema:Place }'
cerbo sparql --file query.rq --json     # or: echo '<query>' | cerbo sparql -
```

Queries are read-only. `cerbo:`, `schema:` (schema.org), `rdf:`, `rdfs:`,
`xsd:` and the other built-in prefixes, plus the vault's own prefixes, need no
`PREFIX` line. SELECT prints a table, ASK prints `true`/`false`, CONSTRUCT
prints Turtle; `--json` prints SPARQL Results JSON or JSON-LD.

## Search by words and meaning

```bash
cerbo index --embeddings                       # once per vault: compute embeddings
cerbo search "поездка в Берлин"                # pages about a trip to Berlin, in any language
cerbo search "ESP32-C3" --mode words           # the word index only, no embeddings needed
cerbo search "weighing ingredients" --mode meaning   # closest in meaning only
cerbo similar <uuid> --limit 5
cerbo search "museums" --annotated schema:Place --json
```

Embeddings are computed on this machine with `intfloat/multilingual-e5-small`,
pinned to one revision and checked by SHA-256. The model (about 490 MB) is
downloaded on first use into `$XDG_CACHE_HOME/cerbo/models/`; set
`CERBO_MODEL_DIR` to use a local copy without network access. Pages changed
since their last embedding are embedded again before each search. The default
`hybrid` mode merges the word ranking with the meaning ranking; until
`cerbo index --embeddings` has run it uses words alone and says so on stderr.
Pages whose similarity stands out from the vault's usual score (μ + 3σ, in
vaults of 20 pages or more) are also linked with `cerbo:similarTo` inside the
index (never in vault files), so SPARQL can query them.

## Rebuild the index

```bash
cerbo index                      # every registered vault, plus the one around the cwd
cerbo index --vault /path/or/id  # one vault
cerbo index --page <uuid>        # one page (incremental)
cerbo index --embeddings         # also refresh embeddings
cerbo index --json               # statistics
```

`cerbo index` regenerates each page's `annotations.ttl` from its content and
rebuilds the semantic index. Run it after bulk imports or editing `page.md`
files by hand; `--page` cannot be combined with `--vault`.

## Symlink tree

```bash
cerbo symlink                    # (re)build <vault>/cerbo/ from the current vault
cerbo symlink --vault /path --json
```

Builds a human-readable tree of relative symlinks named by slug, nested by
`cerbo:virtualPath`, into the UUID store:

```
cerbo/
├── my-notes.md          -> ../vault/<uuid>/page.md
└── research/
    └── rust-ownership.md -> ../../vault/<uuid>/page.md
```

The tree is derived and rebuilt atomically. Only notes are linked; a note
without a `cerbo:slug` gets one made from its title. Details in
[storage.md](storage.md#the-symlink-projection-cerbo).

## Import

```bash
cerbo import-ontology https://schema.org/version/latest/schemaorg-current-https.jsonld
cerbo import-ontology https://example.org/vocab.ttl --prefix ex --namespace https://example.org/vocab#
```

The last form registers `ex` so that `[Bob]{ex:Person}` resolves; see
[links-and-annotations.md](links-and-annotations.md).

```bash
cerbo import-vault ~/Obsidian/notes --dry-run          # what an Obsidian or Tolaria vault would become
cerbo import-vault ~/Obsidian/notes --vault <vault-id> # import it into a registered vault
```

`import-vault` is described under **import-vault** in `man cerbo`.

## Vaults

```bash
cerbo vault list                         # registered vaults; (auto) marks discovered ones
cerbo vault add "Work Notes" /path/to/work-notes.cerbo   # the folder name ends in .cerbo
cerbo vault clone https://forge.example/u/notes.cerbo.git ~/notes.cerbo   # clone a vault repository and register it
cerbo vault remove <vault-id>
cerbo vault active <vault-id>
cerbo vault approve <vault-id>           # promote an auto-registered vault
```

## Git

A vault can be its own git repository, rooted at the vault folder and holding
only vault data. Cerbo never touches a repository around the vault (a code
project); there the vault is a submodule or a repository the project ignores.

HTTPS remotes take your user name and a personal access token (read access
to fetch, write access to push). Cerbo asks on the terminal and keeps them in
the system credential store once they work; headless runs set
`CERBO_GIT_USERNAME` and `CERBO_GIT_TOKEN` instead.

```bash
cerbo git init                                         # repository on main, first commit of the vault data
cerbo git init --remote https://forge.example/u/notes.git
cerbo git init --vault <vault-id>                      # fetch a vault that is an uninitialised submodule
cerbo git status                                       # uncommitted changes as objects: page "Groceries" <uuid>: edited, renamed (was "Shopping")
cerbo git commit -m "Packed for the trip."             # one commit of every change; Cerbo writes subject and trailers
cerbo git log --object <uuid>                          # commits that changed one object, with their Cerbo-Object trailers
cerbo git logout forge.example                         # forget the user name and token stored for a host
```

## Agents

An agent works on a vault through `cerbo mcp`, and you decide what it may do per vault:

```bash
cerbo vault agent Notes                  # print the level: read (default), auto or approve
cerbo vault agent Notes approve          # each change waits for your answer (cerbo approvals)
```

By default an agent can touch nothing outside the vault. Host access lets it work with files elsewhere, under
rules you set. It is a second setting, independent of the level:

```bash
cerbo vault agent Notes host on                            # turn it on
cerbo vault agent Notes host-path add ~/Documents/inbox    # the agent may read here without asking
cerbo vault agent Notes host-path add ~/Projects/out --write   # and write here
cerbo vault agent Notes host                               # print on/off and the list
cerbo vault agent Notes host-path remove ~/Projects/out
cerbo vault agent Notes host off
```

A path on the list is open without asking, within its mode. Any other path waits for your approval, for that one
action, even when the vault is `auto`. Credentials (`~/.ssh`, `~/.gnupg`, `~/.aws`), Cerbo's own files and other
vaults are never available, and the agent has no tool to delete or run anything outside the vault. Every host action
is in the agent change log (`cerbo approvals log`). Host access reduces isolation: keep the list narrow and do not
list your home folder. The full rules are in `man cerbo`, HOST ACCESS under AGENT PERMISSIONS.

An agent can also extend your vocabulary: with permission it creates a vocabulary owned by the vault and adds types
to it (`ontology_create`, `ontology_add_type`), after looking at what exists (`ontology_list`, `ontology_read`). It can import an ontology from a URL (`ontology_import`, which asks you first in an `approve` vault and applies at once in an `auto` one), check and rebuild the index (`index_status`, `index_rebuild`) and restore a page you or it deleted (`trash_list`, `page_restore`).
Its `guide` tool explains the method in four parts (`usage`, `management`, `ontology`, `memory`), also served as the resources `cerbo://system/guide/<topic>`; the same texts are the skills `.agents/skills/cerbo-mcp-<topic>/SKILL.md`.

## Utilities

```bash
cerbo resolve <uuid>     # UUID -> filesystem path
cerbo info               # config dir, cache dir, vaults
```
