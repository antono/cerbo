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
- **Stable links.** Pages link with `cerbo://<uuid>`; renaming never breaks a
  link. Backlinks come from a local index, not from files in the vault.
- **Semantic annotations.** `[Bob]{schema:Person}` marks what a page mentions,
  using schema.org and any ontology you import.
- **SPARQL.** Read-only queries over the vault's knowledge graph, from the CLI
  or the desktop console.
- **Search by meaning.** `cerbo search` and `cerbo similar` find related notes
  across languages with a local embedding model; text never leaves your machine.
- **Desktop and CLI.** A Tauri + Svelte editor with backlinks, similar notes
  and keyboard-driven navigation, and a scriptable CLI with `--json` output.
- **Multiple vaults.** Isolated knowledge bases anywhere on disk, found
  Git-style from the current directory.

## Quick start

```bash
nix develop                        # dev shell with Rust, Bun, Tauri (or `direnv allow`)
nix build .#cerbo-desktop          # desktop app  -> result/bin/cerbo-desktop
nix build .#cerbo                  # CLI          -> result/bin/cerbo
```

```bash
cerbo init                         # turn the current directory into a vault
cerbo page create "My first page"  # prints the page's UUID
cerbo sparql 'SELECT ?t WHERE { ?p schema:name ?t }'
```

Prebuilt Linux releases are on the
[Releases](https://github.com/antono/cerbo/releases) page.

## Documentation

| | |
|---|---|
| [docs/development.md](docs/development.md) | Dev environment, building, tests, releases, repository layout |
| [docs/cli.md](docs/cli.md) | The `cerbo` command line, with the full reference in [`man cerbo`](cli/man/cerbo.md) |
| [docs/desktop.md](docs/desktop.md) | The desktop app: panels, SPARQL console, window, shortcuts |
| [docs/links-and-annotations.md](docs/links-and-annotations.md) | `cerbo://` links and `[Text]{prefix:Type}` annotations |
| [docs/storage.md](docs/storage.md) | What is on disk: the vault store, file formats, cache, config, older formats |

The index of all pages is [docs/README.md](docs/README.md). Feature designs
live in [openspec/](openspec/).

## Tech stack

Rust workspace (`core` library, `cli`, `src-tauri` desktop) ·
[Svelte 5](https://svelte.dev/) + [Carta](https://github.com/BearToCode/carta) +
Tailwind CSS · [Bun](https://bun.sh/) · [Nix Flakes](https://nixos.org/explore/#nix-flakes) ·
[Oxigraph](https://github.com/oxigraph/oxigraph) for the RDF store.

## License

LGPL-3.0-or-later

<!-- cerbo:begin -->
# cerbo

The pages of this Cerbo vault, by folder. Cerbo keeps this list up to date.

- [Cerbo Tutorial](vault/0e360eba-5a4d-4b72-9367-054ba81520ad/page.md)
- [Index](vault/6361b1e9-33c8-45e4-bdc6-7b396ce8f8c8/page.md)

## Cerbo Tutorial/1. Basic

- [1. Core Concepts](vault/ef0baea4-b6b8-4511-bd35-d4d06666c2d2/page.md)
- [2. Getting Started](vault/5231411a-0944-43af-ba0b-db0f663ea3ef/page.md)
- [3. AI Agents and MCP](vault/1b051d69-606b-42d6-b02b-fc3e117f8156/page.md)
- [4. Links and Backlinks](vault/012a4b34-4545-4f27-ada7-e0756c95dcdf/page.md)
- [5. Tips and Cheat Sheet](vault/14b834c3-edc6-43b0-b9c5-7870820d4167/page.md)

## Cerbo Tutorial/2. Medium

- [6. Annotations](vault/ad5a3acc-9733-4d25-a28d-46a661680af7/page.md)
- [7. Search by Meaning](vault/af85cd22-73ce-4be2-9cd0-a49d69d26415/page.md)
- [8. Views and Databases](vault/c4fdafb7-a0ab-4515-8060-e870a2fa2ae3/page.md)
- [9. Git Sync](vault/d8ba3fdd-cfe7-4afe-928a-3a3e0e2c1bdd/page.md)

## Cerbo Tutorial/3. Advanced

- [10. SPARQL Queries](vault/67942c2b-43a1-4b20-9445-4f2dcb658212/page.md)
<!-- cerbo:end -->
