<p align="center">
  <img src="src-tauri/icons/icon.png" alt="Cerbo icon" width="128" height="128">
</p>

<h1 align="center">Cerbo</h1>

<p align="center">
  A local-first Markdown wiki with a knowledge graph underneath.<br>
  <em>Cerbo</em> (/ˈt͡serbo/) is Esperanto for "brain".
</p>

Cerbo keeps your notes as plain files you own, gives every page a permanent
UUID so links never break, and indexes the result as an RDF graph you can
query with SPARQL or search by meaning. It ships as a desktop app and as a
`cerbo` command-line tool that share the same vault format.

<p align="center">
  <img src="docs/images/cerbo-desktop.png" alt="The Cerbo desktop app: folders in the sidebar, a page with annotated places and people, backlinks on the right" width="900">
</p>

## Features

- **Local-first, plain files.** Every note is a Markdown file in the
  vault's `vault/` folder you can commit, sync and grep. No cloud, no database lock-in.
- **Stable links.** Pages link with `cerbo:///<uuid>`; renaming never breaks a
  link. Backlinks come from a local index, not from files in the vault.
- **Semantic annotations.** `[Bob]{schema:Person}` marks what a page mentions,
  using schema.org and any ontology you import.
- **SPARQL.** Read-only queries over the vault's knowledge graph, from the CLI
  or the desktop console.
- **Search by words and meaning.** `cerbo search` merges a word index with a
  local embedding model, so exact names and related notes in other languages
  are both found; `cerbo similar` finds related notes. Text never leaves your
  machine.
- **Desktop and CLI.** A Tauri + Svelte editor with backlinks, similar notes
  and keyboard-driven navigation, and a scriptable CLI with `--json` output.
- **Agents.** Claude Agent, OpenCode, Codex, Antigravity or the built-in Agilo
  works on a vault in the desktop app's Agent tab, and any other MCP client
  through `cerbo mcp`, within the level you set per vault: read, approve each
  change, or auto. What an agent remembers is kept in the vault, and a long
  answer can open as a temporary object that you save or discard.
- **More than pages.** Canvases (boards of cards and arrows in the JSON Canvas
  format), databases with typed columns, and views: extra sidebar trees over
  any objects, ordered by dragging, that move nothing.
- **Git sync.** A vault can be its own git repository, over HTTPS or SSH;
  Cerbo commits, syncs, shows the history of the vault and of each object, and
  restores earlier versions.
- **Import.** Bring in an Obsidian or Tolaria vault, from the app or with
  `cerbo import-vault`.
- **Multiple vaults.** Isolated knowledge bases anywhere on disk, found
  Git-style from the current directory.

## Quick start

```bash
devenv shell                       # dev shell with Rust, Bun, Tauri (or `direnv allow`)
nix build .#cerbo-desktop          # desktop app  -> result/bin/cerbo-desktop
nix build .#cerbo -o result-cli    # CLI          -> result-cli/bin/cerbo
```

```bash
cerbo init "My Notes"              # new vault in ./my-notes.cerbo
cd my-notes.cerbo
cerbo page create "My first page"  # prints the page's UUID
cerbo sparql 'SELECT ?t WHERE { ?p schema:name ?t }'
```

Prebuilt `.deb` packages of the desktop app are on the
[Releases](https://github.com/antono/cerbo/releases) page; the CLI and the
daemon come from Nix.

## Tutorial

The tutorial about Cerbo is written in Cerbo itself: [tutorial.cerbo](tutorial.cerbo/README.md)
in this repository is an ordinary vault, with ten short chapters from the first
note to SPARQL and a page for every key concept. Open it in the app and learn
by clicking through its links, backlinks and annotations:

```bash
git clone https://github.com/antono/cerbo.git
cerbo vault add Tutorial cerbo/tutorial.cerbo   # or Ctrl+Shift+O in the app
```

Then choose it in the vault selector (`Ctrl+O`) and start with the page
"Cerbo Tutorial".

## Documentation

| | |
|---|---|
| [docs/development.md](docs/development.md) | Dev environment, building, tests, releases, repository layout |
| [docs/devenv.md](docs/devenv.md) | Working in the devenv shell: worktrees and ports, the Android profile |
| [docs/cli.md](docs/cli.md) | The `cerbo` command line, with the full reference in [`man cerbo`](cli/man/cerbo.md) |
| [docs/desktop.md](docs/desktop.md) | The desktop app: panels, SPARQL console, window, shortcuts |
| [desktop/README.md](desktop/README.md) | The native GTK desktop `cerbo-gtk`, which is to replace the app above: crates, looks, tests |
| [docs/links-and-annotations.md](docs/links-and-annotations.md) | `cerbo://` links and `[Text]{prefix:Type}` annotations |
| [docs/storage.md](docs/storage.md) | What is on disk: the vault store, file formats, cache, config, older formats |

The index of all pages is [docs/README.md](docs/README.md). Feature designs
live in [openspec/](openspec/).

## Tech stack

Rust workspace (`core` library, `cli`, `cerboid` daemon, `src-tauri` desktop,
`desktop/` native desktop on GTK 4, libadwaita and relm4) ·
[Svelte 5](https://svelte.dev/) + [CodeMirror 6](https://codemirror.net/) +
Tailwind CSS · [Bun](https://bun.sh/) · [Nix Flakes](https://nixos.org/explore/#nix-flakes) ·
[Oxigraph](https://github.com/oxigraph/oxigraph) for the RDF store.

## License

LGPL-3.0-or-later
