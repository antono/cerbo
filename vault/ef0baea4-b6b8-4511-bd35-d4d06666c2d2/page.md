# 1. Core Concepts

← [Cerbo Tutorial](cerbo:///0e360eba-5a4d-4b72-9367-054ba81520ad)

Cerbo (Esperanto for "brain") is an **AI-native knowledge base**. It is a local-first Markdown wiki with a knowledge graph underneath, built to be a **memory layer for AI agents** as much as a notebook for you.

> **In plain words:** an AI assistant forgets everything when the chat ends. Cerbo gives it a long-term memory that you also own and can read: plain text files on your disk, with links and meaning that both you and the agent can search.

## Why "AI-native"?

- **Agents are first-class users.** Through MCP an agent gets the same powers you have: search by words and by meaning, SPARQL queries, backlinks, creating and linking pages, views and databases.
- **The vault is the agent's memory.** What an agent learns (facts about the project, your preferences, decisions) it can save as **memories** in the vault. Every later session starts with them.
- **Structure helps the agent.** Stable links, typed annotations and the graph let an agent find "every place mentioned" exactly, not by guessing.
- **You stay in control.** Every agent change goes through a permission level (read-only, approve, auto), shows as a diff, is logged, and can be undone: deletes go to the trash, and history lives in Git.
- **Your data stays yours.** Plain Markdown on your disk. Search by meaning runs locally.

```mermaid
flowchart LR
    U[You] -- write & approve --> V[(Vault: Markdown + graph)]
    A[AI agents] -- MCP tools --> V
    V -- search, links, SPARQL, memories --> A
    V -- notes, backlinks, views --> U
```

## How notes become a graph

```mermaid
flowchart LR
    A[Markdown page] --> C[Links cerbo:///uuid]
    A --> D["Annotations [Text]{prefix:Type}"]
    C --> E[(Knowledge graph)]
    D --> E
    A --> F[(Embeddings)]
    E --> G[SPARQL queries]
    E --> H[Backlinks]
    E --> I[Views]
    F --> J[Search by meaning]
```

## The building blocks

| Idea | What it means |
|------|---------------|
| **Page** | A Markdown file with a title and a permanent UUID. |
| **UUID** | A long unique ID, for example `123e4567-e89b-12d3-a456-426614174000`. It never changes, even when you rename the page. |
| **Link** | `[title](cerbo:///<uuid>)`. The three slashes mean "a page in this vault". |
| **Backlinks** | The list of pages that link *to* the current page. Cerbo computes it for you. |
| **Folder** | A virtual path, such as `projects/2026`. Moving a page only changes this path. |
| **View** | An extra sidebar tree for one task. It never moves pages, and one page can appear in many views. |
| **Annotation** | `[Text]{prefix:Type}` gives a word a type, for example a person or a place. |
| **Database** | A table of typed rows (string, number, bool, date, ref, page). |
| **Memory** | A note an agent keeps about the vault or about you, stored in the vault. |
| **Trash** | Deleting moves a page to `trash/`, and you can restore it. |

> **Why UUIDs?** In most wikis a link points to a page *name*, so renaming a page breaks every link to it. Cerbo links point to the ID, so a rename is safe, for you and for agents.

## Where things live

- `cerbo.toml`: vault settings, its id and registered prefixes.
- `vault/<uuid>/page.md`: the text of each page.
- `trash/`: deleted pages, ready to restore.
- The search index, embeddings, agent sessions and the agent change log are kept outside the vault, in your user directories.
