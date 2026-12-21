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
- **Search by words and meaning.** `cerbo search` merges a word index with a
  local embedding model, so exact names and related notes in other languages
  are both found; `cerbo similar` finds related notes. Text never leaves your
  machine.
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
[Svelte 5](https://svelte.dev/) + [CodeMirror 6](https://codemirror.net/) +
Tailwind CSS · [Bun](https://bun.sh/) · [Nix Flakes](https://nixos.org/explore/#nix-flakes) ·
[Oxigraph](https://github.com/oxigraph/oxigraph) for the RDF store.

## License

LGPL-3.0-or-later

<!-- cerbo:begin -->
# cerbo

The pages of this Cerbo vault, by folder. Cerbo keeps this list up to date.

- [Cerbo Tutorial](vault/0e360eba-5a4d-4b72-9367-054ba81520ad/page.md)
- [Concepts](vault/341a2c9f-a428-4546-8abf-5b0788092ba9/page.md)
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

## Concepts

- [Agent](vault/1ed35740-a914-42a4-86c4-ad3beb1f242b/page.md)
- [Agilo](vault/07cf5cf5-82eb-4d60-8809-074236c402c7/page.md)
- [Annotation](vault/04b567d3-b3ab-4f91-b257-77700c0b4a5d/page.md)
- [Approval](vault/243eb146-4264-4521-9ddd-b2bc2f9972e8/page.md)
- [Backlinks](vault/1ed27336-6f65-4cd1-b878-4d918f20e998/page.md)
- [Chat Context](vault/3d8e7ab8-42cb-43ca-9ed5-bf785520b176/page.md)
- [Database](vault/95417a6b-6fb5-49d0-98d2-7867e21a7825/page.md)
- [Folder](vault/f4b2d001-939c-4446-877e-965e7003c504/page.md)
- [Git Sync](vault/1bcef174-7fda-4ab1-a414-fd0c5f6c9674/page.md)
- [Host Access](vault/5728a52a-ad1d-4501-ab94-03d349e0eac2/page.md)
- [Knowledge Graph](vault/7d63f6ae-dcbb-448c-8abe-ee96f987082a/page.md)
- [Link](vault/91ec057e-4b8c-4603-8731-672d4e1648d7/page.md)
- [MCP](vault/076f8d88-af45-40d4-b4fe-cb037e862aee/page.md)
- [Memory](vault/811f9743-2ba5-497e-a3ea-5c52be3e881a/page.md)
- [Page](vault/e3e19ec8-b687-48f4-8fba-3e258fd0e7c4/page.md)
- [Permission Level](vault/8f55780c-4c6b-4f15-bb2c-bf147e2ffb3f/page.md)
- [Sandbox](vault/50cc0e34-e932-4b2f-bdd0-a7129fb8fbac/page.md)
- [Search by Meaning](vault/06e52215-e6c2-4445-96df-9d5367bb3f92/page.md)
- [SPARQL](vault/5f7646e1-2d97-4372-a32f-95524627aea6/page.md)
- [Trash](vault/ccf5b563-0b29-4989-8822-a20d87165457/page.md)
- [UUID](vault/9af37537-344e-44c7-a2a9-e1a53ade225c/page.md)
- [Vault](vault/0eee6ec5-6f8b-4075-a07a-2a2562e26d42/page.md)
- [View](vault/8a4c72d4-f29f-4a01-b85b-a215ec34090a/page.md)
- [Vocabulary](vault/ac3bf1f3-0282-4959-9364-898cdc283c8e/page.md)
<!-- cerbo:end -->
