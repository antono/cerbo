# Storage layout

## Overview

Cerbo stores every object under a UUID. A vault is a plain folder: its id and
prefixes sit in `cerbo.toml`, its objects in `vault/`, its deleted objects in
`trash/`, all at the vault root and all meant to be committed. Alongside them,
`cerbo symlink` materialises a human-navigable `cerbo/` tree of symlinks into
`vault/` — the objects are the truth, the tree is a projection you can throw
away and rebuild.

A vault folder is named `<slug>.cerbo` (its git repository
`<slug>.cerbo.git`); a vault inside another git repository is exempt.
`cerbo init NAME` makes `./<slug>.cerbo/`. A vault that Cerbo places itself
goes to the vault storage: `vaults_dir` of `storage.toml` when set, else
`$XDG_DATA_HOME/cerbo/vaults/` (`~/.local/share/cerbo/vaults/` by default), as
`<slug>.cerbo/`, then `<slug>-2.cerbo/`. See VAULT STORAGE and VAULT FOLDER
NAMES in `man cerbo`.

## Directory Structure

```
my-vault.cerbo/
├── cerbo.toml                   # Vault id and [prefixes.*]; makes the folder a vault
├── vault/                       # UUID-based object storage — the source of truth
│   ├── <uuid-1>/                # Object directory
│   │   ├── page.md              # Page content (Note, Memory)
│   │   ├── ontology.ttl         # Vocabulary, Turtle (Ontology objects only)
│   │   ├── meta.ttl             # Object metadata (Turtle RDF)
│   │   ├── annotations.ttl      # HackMD annotations
│   │   ├── view.toml            # The tree of a view; the layout of All notes (View objects only)
│   │   ├── schema.toml          # Tables and columns (Database objects only)
│   │   ├── tables/<name>.csv    # One file per table (Database objects only)
│   │   ├── canvas.json          # The board, JSON Canvas (Canvas objects only)
│   │   └── <file>               # Attached file (Attachment type)
│   ├── <uuid-2>/
│   └── ...
├── trash/                       # Deleted objects, committed like the rest
│   └── <timestamp>-<uuid>/      # One entry per deletion, contents intact
├── README.md                    # Your text + Cerbo block listing the pages by folder
├── AGENTS.md                    # Your text + Cerbo block guiding coding agents
├── cerbo/                       # Symlink projection, rebuilt by `cerbo symlink`
│   ├── rust-ownership.md -> ../vault/<uuid>/page.md
│   └── notes/
│       └── rust.md -> ../../vault/<uuid>/page.md
├── .gitignore                   # Ignores /cerbo/ only
├── .gitattributes               # Written by `cerbo git init`: attachments in Git LFS, .ttl merged by triples
├── mcp.toml                     # Which of your MCP servers this vault's agents get (once set; committed with the vault)
├── actual-content.md            # Regular files in the vault (not managed by Cerbo, never committed by `cerbo git`)
└── other-files/
```

`README.md` and `AGENTS.md` are guide files, not objects. Cerbo writes only the
text between the lines `<!-- cerbo:begin -->` and `<!-- cerbo:end -->`; text
above and below is kept byte for byte. See GUIDE FILES in `man cerbo`.

### Sidebar layout

The sidebar layout (folder order and folders without pages) belongs to the
"All notes" default view, a view object like any other: `vault/<uuid>/`, where
`<uuid>` is the UUIDv5 of the vault id, so every clone of the vault writes the
same object and git merges it like any edit. Its `meta.ttl` has the class
`schema:ItemList`, the title "All notes" and `cerbo:defaultView true`, and lists
no pages. Its `view.toml` holds the layout:

```toml
# Sidebar layout of All notes, written by Cerbo. Safe to edit by hand.
all_pages = true
pinned = ["projects/2026"]

[order]
"" = ["<uuid>", "notes/"]
```

`all_pages = true` means every page is shown, placed by its `virtualPath`; the
layout only orders rows and adds empty folders, it never hides a page. The
object is written on the first layout change (create, reorder, rename or delete
a folder) and never on a read: a vault without it shows the default order. It
cannot be deleted or trashed and has no nodes for the view tools to edit. In
git it shows as `view <uuid> created "All notes"`, later `edited`.

Builds between the flat layout and this object kept the layout in
`<root>/tree.toml`. Opening such a vault (desktop app, `cerboid`, or a `cerbo`
command that works on pages or objects) moves the file into the object and removes it; when the object already
exists the file is left alone with a warning, and a file that does not parse is
not moved.

A vault made by an older Cerbo keeps all of this under a hidden `.cerbo/`
folder (`.cerbo/objects/`, `.cerbo/trash/`, `.cerbo/vault.toml`,
`.cerbo/ontology-map.toml`, `.cerbo/tree.toml`). No command except
`cerbo migrate` opens it; see [Older vaults](#older-vaults).

## Object Types

Each object's class is recorded in `meta.ttl` as `rdf:type`. The class decides
how Cerbo treats the object. The type table lives in `core/src/object.rs`
(`ObjectType`); the daemon and the desktop app take labels, text files and the
diff flag from it. A type is *diffable* when its files are text, so History and
the agent panel can show a word diff of a change.

| Type (JSON) | `rdf:type` | Text files | Diffable |
|------|------------|------------|----------|
| Note | `schema:NoteDigitalDocument` | `page.md` | yes |
| Memory | `cerbo:AgentMemory` | `page.md` | yes |
| Database | `schema:Dataset` | `schema.toml`, `tables/*.csv` | yes |
| Ontology | `schema:DefinedTermSet` | `ontology.ttl` | yes |
| View | `schema:ItemList` | `view.toml` | yes |
| Canvas | `cerbo:Canvas` | `canvas.json` | yes |
| Attachment | `schema:MediaObject` | — (the file itself) | no |

The older JSON names `Product` and `Source`, and `schema:WebPage` (the read-only
web pages older versions imported from a URL), read as a Note.

An object may carry further `rdf:type` values (for example `schema:Recipe` on a
note); Cerbo ignores them. An object that carries two or more of the classes
above is refused with an error naming its UUID and both classes: Cerbo neither
reads nor rewrites it until one class is removed by hand.

### 1. Note (Page)
- **Directory**: `vault/<uuid>/`
- **Files**: `page.md`, `meta.ttl`, `annotations.ttl`
- **Description**: Markdown pages people write

### 2. Attachment
- **Directory**: `vault/<uuid>/`
- **Files**: `<filename>`, `meta.ttl` (no `page.md`)
- **Description**: File attachments (images, PDFs, etc.). A file named
  `meta.ttl` or `page.md` is stored as `attachment-<name>`.

### 3. Ontology
- **Directory**: `vault/<uuid>/`
- **Files**: `ontology.ttl`, `meta.ttl` (no `page.md`)
- **Read-only**: Imported ones (Schema.org, FOAF, `cerbo import-ontology`) yes;
  a vocabulary the vault owns (`cerbo:vaultOwned`) accepts new types
- **Description**: A vocabulary of classes and properties. `meta.ttl` holds only
  the object (title, dates, the address it was imported from); `ontology.ttl`
  holds the vocabulary as Turtle, sorted so that writing it again gives the same
  file. An import reads any RDF format (Turtle, N-Triples, N-Quads, TriG,
  RDF/XML, JSON-LD) and refuses a file that is not RDF. When a vault is opened,
  an ontology of the older shape (its file in `page.md`, or its types in
  `meta.ttl`) is moved to `ontology.ttl`; a `page.md` that is not RDF is left
  alone with a warning. The semantic index reads `ontology.ttl` into the
  object's graph.

### 4. Memory
- **Directory**: `vault/<uuid>/`
- **Files**: `page.md`, `meta.ttl`, `annotations.ttl`
- **Description**: What an agent remembers about the vault. `meta.ttl` also
  holds `schema:description` and `cerbo:memoryKind` (`user`, `feedback`,
  `project` or `reference`). New ones go to the folder `Agent memory`. A
  memory is not listed as a page.

### 5. Database
- **Directory**: `vault/<uuid>/`
- **Files**: `meta.ttl`, `schema.toml`, `tables/<name>.csv` (no `page.md`)
- **Description**: Tables of typed rows. `schema.toml` names the tables and
  their columns; each table's rows are one CSV file whose `id` column holds
  the row ids.

### 6. View
- **Directory**: `vault/<uuid>/`
- **Files**: `meta.ttl`, `view.toml` (no `page.md`)
- **Description**: An alternative sidebar tree over the same objects.
  `meta.ttl` has one `schema:hasPart` per object the view lists; `view.toml`
  holds the tree. The default view is described under
  [Sidebar layout](#sidebar-layout).

### 7. Canvas
- **Directory**: `vault/<uuid>/`
- **Files**: `meta.ttl`, `canvas.json` (no `page.md`)
- **Description**: A board of cards and edges in the JSON Canvas format.

## How writes reach disk

Every file Cerbo writes into a vault is replaced atomically: the bytes go to a
temporary file in the destination's own directory, are flushed to storage, and
are then renamed over the destination, after which the directory entry itself is
flushed. A reader always sees either the complete previous content or the
complete new content, and a write that fails part-way — a full disk, a killed
process — leaves the previous content intact.

A crash between the write and the rename can leave a `.cerbo-tmp-*` sibling
behind. Those are ignored by page listings, link resolution, indexing and the
symlink projection, and are safe to delete.

## The symlink projection (`cerbo/`)

`cerbo symlink` rebuilds `cerbo/` from scratch out of the object store. Every
note with a `page.md` becomes one relative symlink named
`<slug>.md`, nested under its `cerbo:virtualPath` if it has one. Relative targets
keep the repository portable. `<slug>` is the note's `cerbo:slug`, or one made
from its title when it has none.

- The tree is derived, never authoritative. Deleting it loses nothing.
- Two objects that would land on the same path are a **collision**: the rebuild
  refuses and names both UUIDs. Resolve it by changing one object's
  `cerbo:slug` or `cerbo:virtualPath`.
- The rebuild refuses to wipe a `cerbo/` that contains anything other than
  symlinks into `vault/`, so a stray file of yours is never destroyed.
- Only notes are linked. Every other type (Memory, Database, Canvas, Ontology,
  View, Attachment), trashed objects and objects without a `page.md` produce no
  symlink.
- `cerbo/` is in `.gitignore`; commit `cerbo.toml`, `vault/` and `trash/` instead.

## Trash

`cerbo page delete` moves the object's directory to
`trash/<timestamp>-<uuid>/` instead of destroying it. Every file inside is
preserved byte-for-byte — the move is a rename, not a copy — so the object can
be restored: from the Trash view of the desktop app, with the MCP tool
`page_restore`, or by moving the directory back under `vault/<uuid>/` (there
is no `cerbo` command for it).

- The timestamp makes each deletion its own entry: deleting, recreating and
  deleting the same UUID again leaves two entries, neither overwriting the other.
- Trash is outside the live object set. Indexing, the semantic index, page
  listing, link resolution and the symlink projection all ignore it. A live page
  that still links to a trashed object reports a **broken link**; the object is
  never resurrected.
- **Nothing prunes the trash.** It grows until you empty it (**Empty trash** in
  the Trash view of the desktop app) or remove entries yourself.
  The trash is not git-ignored: a page trashed on one machine arrives
  trashed on another, and can be restored there. In git a delete shows as a
  rename from `vault/<uuid>/` to `trash/<timestamp>-<uuid>/`.

## File Formats

`meta.ttl`, `annotations.ttl` and `ontology.ttl` are valid Turtle, written and
read with a real RDF parser. Every prefix used is declared in the document, and
every literal is escaped, so any character a title can hold round-trips exactly.

### meta.ttl (Turtle RDF)
```turtle
@prefix rdf: <http://www.w3.org/1999/02/22-rdf-syntax-ns#> .
@prefix xsd: <http://www.w3.org/2001/XMLSchema#> .
@prefix schema: <https://schema.org/> .
@prefix cerbo: <cerbo://system/ontology/> .
<cerbo:///f7e435db-9740-4a2a-8e57-b439c4f8bb18> a schema:NoteDigitalDocument ;
	schema:name "My Page" ;
	schema:dateCreated "2024-01-01T00:00:00Z"^^xsd:dateTime ;
	schema:dateModified "2024-01-01T00:00:00Z"^^xsd:dateTime ;
	cerbo:slug "my-page" ;
	cerbo:virtualPath "notes/rust" .
```

The subject is the object's own IRI. `schema:url` appears only on objects imported
from an address (an ontology, or a web page imported by an older version) and holds it as an IRI (`schema:url <https://example.com/>`);
`schema:encodingFormat` (the MIME type) appears only on Attachments.
`schema:name` is the **only** home of a page's title: the H1 in `page.md` is a
convenience copy, and Cerbo never reads it back.

`schema:` is the real schema.org namespace, `https://schema.org/`. Terms that
have no schema.org equivalent stay in Cerbo's own namespace: `cerbo:slug`,
`cerbo:virtualPath`, `cerbo:position`, `cerbo:unresolvedType`,
`cerbo:defaultView`, `cerbo:vaultOwned`, `cerbo:memoryKind` and the classes
`cerbo:AgentMemory` and `cerbo:Canvas`.

### annotations.ttl (Turtle RDF)

Each annotation becomes an entity the page mentions. For a `page.md` whose third
line is `I visited [Berlin]{schema:Place} with [Bob]{ex:Person}.` and a vault
with no `ex` prefix registered:

```turtle
@prefix rdf: <http://www.w3.org/1999/02/22-rdf-syntax-ns#> .
@prefix xsd: <http://www.w3.org/2001/XMLSchema#> .
@prefix schema: <https://schema.org/> .
@prefix cerbo: <cerbo://system/ontology/> .
<cerbo:///<uuid>> schema:mentions _:m0 .
_:m0 schema:name "Berlin" ;
	a schema:Place ;
	cerbo:position "3:10" .
<cerbo:///<uuid>> schema:mentions _:m1 .
_:m1 schema:name "Bob" ;
	cerbo:unresolvedType "ex:Person" ;
	cerbo:position "3:38" .
```

- `rdf:type` is the full type IRI: the prefix's namespace followed by the local
  name. Types outside `schema:` are written as full IRIs, for example
  `a <http://xmlns.com/foaf/0.1/Person>`.
- `cerbo:position` is `"line:column"`: the 1-based line and the 0-based character
  offset of the opening `[` on that line.
- An annotation whose prefix cannot be resolved (unknown, or missing as in
  `[Bob]{Person}`) is kept with `cerbo:unresolvedType "prefix:Type"` and no
  `rdf:type`, and indexing prints a warning naming the prefix. Once the prefix is
  registered, `cerbo index` turns it into a real type.
- The file is rewritten on every index of the page. A page whose last annotation
  was removed gets a file with no `schema:mentions` statements.

### cerbo.toml

The vault's own `cerbo.toml` holds its id, an optional `[git]` table and, in
`[prefixes.*]` tables, maps
each annotation prefix to a namespace IRI and, optionally, to the ontology
object that documents it:

```toml
id = "b2c3bff2-312f-4636-b26b-ff2d8352b55c"

[prefixes.ex]
namespace = "https://example.org/vocab#"
ontology = "123e4567-e89b-12d3-a456-426614174000"

[git]
fetch_interval_minutes = 137   # how often `cerboid` fetches the remote; 0: never
```

- Built-in prefixes need no entry: `schema` (`https://schema.org/`), `foaf`,
  `dcterms`, `skos`, `rdf`, `rdfs`, `owl` and `xsd`, each with its usual
  namespace. A vault entry for one of them wins over the built-in one.
- Entries are added by `cerbo import-ontology <url> --prefix ex --namespace
  https://example.org/vocab#`, and when a vocabulary is created or imported
  in the app or with the MCP ontology tools. `cerbo init` writes the file with a fresh id and an empty map,
  plus entries for the bundled Schema.org and
  FOAF ontologies when it could fetch them.
- The file is TOML, rewritten atomically. Unknown top-level keys are kept. A
  file that does not parse or has no `id` is an error naming it.
- Only the vault's own map is used. Two vaults may bind the same prefix to
  different namespaces.

## The semantic index (outside the vault)

Backlinks and SPARQL queries are answered by a derived index of each vault's
knowledge graph. It lives in the user cache, never in the vault:

```
$XDG_CACHE_HOME/cerbo/index/<key>/   # ~/.cache/cerbo/index/ by default
  LOCK                      # held by one Cerbo process for one operation
  state.json                # live generation, format version, vault path
  graph-<gen>/              # Oxigraph store, one named graph per object
  fingerprints-<gen>.bin    # file stats used to notice outside changes
  lexical-<gen>.bin         # the word index used by search
  vectors-<gen>.bin         # embeddings, once `cerbo index --embeddings` ran
  STALE                     # set when an update failed; the next use rebuilds
```

`<key>` is the first 16 hex characters of the SHA-256 of the vault's canonical
path, so every vault on a machine has its own index.

- The graph holds each object's `meta.ttl`, `annotations.ttl` and
  `ontology.ttl` triples plus one `<object> schema:citation <target>` per
  distinct object link in its `page.md` (for a canvas, in its cards), triples
  for database rows and labelled canvas edges, and, once embeddings exist, a
  graph of similarity links. Every IRI is made absolute, `cerbo://<vault>/<uuid>`, and each
  object's triples are in the named graph that is its own IRI. Backlinks of X are
  the objects citing X and the views listing it.
- It is built by the first command that needs it, rebuilt automatically when it
  comes from another format version, vault path or vault id, is marked stale
  or cannot be read, and caught up before
  every answer with files changed by git, sync or an editor. Saving a page
  updates only that page's graph.
- `cerbo index` rebuilds it into a new generation and switches to it atomically;
  an interrupted rebuild leaves the previous one working. `cerbo index --page`
  replaces only that page's graph.
- Deleting the directory loses nothing. Indexes of moved or deleted vaults stay
  in the cache until removed by hand.
- `cerbo sparql '<query>'` queries it read-only; see the man page.

## Other derived data in the user cache

Besides the semantic index, `$XDG_CACHE_HOME/cerbo/` (`~/.cache/cerbo/` by
default) holds:

```
models/<revision>/       # the embedding model, downloaded on first use
state.toml               # active vault, last open page, git fetch state (with state.toml.lock)
<vault-id>/              # search-history.toml and git-journal.toml of that vault
temporary/<vault-id>/    # temporary objects made by agents, until saved or discarded
import-locks/            # held while an import runs
desktop.lock             # held by a running desktop app; see below
desktop-links.sock       # hands `cerbo:` links to the running desktop app
run/                     # the daemon's socket and lock, only without XDG_RUNTIME_DIR
```

`cerboid`'s socket and lock are normally in `$XDG_RUNTIME_DIR/cerbo/`.

`desktop.lock` is an advisory lock. Every running desktop app (and `cerboid`)
holds it shared, so a bulk rewrite of vault files can take it exclusively,
without waiting, and write nothing when it cannot. No current command does.

## Configuration (outside the vault)

`$XDG_CONFIG_HOME/cerbo/` (`~/.config/cerbo/` by default) holds:

```
vaults.toml          # vaults registered with `cerbo vault add`: id, name, path
vaults.auto.toml     # vaults discovered from the current directory (shown as "(auto)")
ui.toml              # desktop settings: theme, zoom, panels, window size, tree filter
cursor.toml          # caret position per page
storage.toml         # optional: `vaults_dir`, the vault storage folder
git.toml             # git author identity
agents.toml          # what agents may do in each vault, and how they are run
agent-changes.jsonl  # the log of agents' changes (`cerbo approvals log`)
agilo.toml           # settings of Agilo, the built-in agent
agent-defaults.toml  # default model and options per agent
agent-choices.toml   # the models and options each agent last offered
move.toml, move.lock # progress of a running `cerbo vault move`
```

`cerbo info` prints both directories and the registered vaults.

## Other data (outside the vault)

`$XDG_DATA_HOME/cerbo/` (`~/.local/share/cerbo/` by default) holds `vaults/`
(the vault storage), `sessions/<vault-id>/` (agent chats, kept outside the
vault) and `agents/<agent>/home` (the private home of each sandboxed agent).

## Links and annotations

Pages link with `cerbo:///<uuid>` and annotate with `[Text]{prefix:Type}`; both
are described in [links-and-annotations.md](links-and-annotations.md). The
resulting `annotations.ttl` format is above.

## Older vaults

Cerbo does not read the formats of older builds: object links written as
`cerbo://<uuid>` or `cerbo://objects/<uuid>`, IRIs under `cerbo://ontology/`
or `cerbo://vocab/`, the private `cerbo:type`/`cerbo:title` vocabulary, and
`meta.ttl` that is not valid Turtle (reading such an object fails with an error
naming its UUID). Re-import such a vault from its source with
`cerbo import-vault`. The other leftovers below are harmless.

### `backrefs.ttl`

Older Cerbo builds cached backlinks in a `backrefs.ttl` file inside each linked
object (`<target> cerbo:hasBacklink <source>`), so saving one page rewrote other
objects' files. Cerbo neither writes nor reads these files any more. A leftover
file is ignored, and the next full `cerbo index` deletes every one in live
objects and reports the count (`legacy_backrefs_removed` with `--json`).

**Upgrade Cerbo on every device that syncs the vault.** An older build keeps
writing `backrefs.ttl` (ignored here and removed again by the next full
`cerbo index`) and reads backlinks only from those files. To roll back, restore
the files from git or sync history, or run the older build's `cerbo index`.

### `index.json`

Older builds kept a title-to-UUID lookup in `.cerbo/index.json`. Nothing reads
it any more (titles are resolved from `meta.ttl`). `cerbo migrate` removes it
together with the rest of `.cerbo/`.

### Slug-based vaults

Vaults from before the UUID store kept `<slug>/page.md` and `[[Title]]` links.
They cannot be read: create a new vault and move the content over by hand.

### The `.cerbo/` layout

Vaults made before the flat layout keep everything under `.cerbo/`. Every
command except `cerbo migrate` refuses such a vault with a pointer to the
migration, and the desktop app offers it in a dialog. `cerbo migrate [PATH]`
moves `.cerbo/objects/<uuid>/` to `vault/<uuid>/` (one rename per object, bytes
unchanged), `.cerbo/trash/` to `trash/`, `.cerbo/import-staging/` to
`.cerbo-import-staging/` and `.cerbo/tree.toml` into the "All
notes" view object ([Sidebar layout](#sidebar-layout)),
merges `.cerbo/vault.toml` and `.cerbo/ontology-map.toml` into `cerbo.toml`,
drops `/.cerbo/trash/` from `.gitignore`, writes the guide files and removes
`.cerbo/`. It never overwrites anything and can be rerun after an
interruption; see `man cerbo`.

A vault from before 30 November 2026 cannot be migrated. It keeps its prefix
map in `.cerbo/ontology-map.json` and its pages call themselves
`cerbo://objects/<uuid>` (with `cerbo://ontology/` terms), forms nothing reads
since `unify-cerbo-uris`. `cerbo migrate` refuses it before moving anything or
making a commit, and the dialog shows the reason with Cancel only. Import its
notes again with `cerbo import-vault`.

`cerbo migrate --git` (and the dialog's "Create repository and migrate", or
"Commit and migrate" for a vault that already is its own repository) first
commits the old layout, creating a repository at the vault root when there is
none, then commits the migration as `Migrate vault to flat layout`. Both
commits carry `Cerbo-Trigger: migrate`, and git shows every object move as a
rename. The dialog's plain Migrate commits nothing, so it works when git
cannot commit (no author, a detached HEAD). If the migration commit fails
after the files moved, rerunning `cerbo migrate --git` makes it. A vault
inside another repository, or next to files that are not vault files, gets no
repository and no commit: commit your own work first, or move the vault into
a folder of its own.
