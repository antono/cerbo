# 1. Core Concepts

← [Cerbo Tutorial](cerbo:///0e360eba-5a4d-4b72-9367-054ba81520ad) · 📖 [Concepts](cerbo:///341a2c9f-a428-4546-8abf-5b0788092ba9)

[Cerbo]{schema:SoftwareApplication} ([Esperanto]{schema:Language} for "brain") is an **[AI-native knowledge base]{schema:DefinedTerm}**. It is a [local-first]{schema:DefinedTerm} [Markdown]{schema:ComputerLanguage} wiki with a [knowledge graph](cerbo:///7d63f6ae-dcbb-448c-8abe-ee96f987082a) underneath, built to be a **[memory layer for AI agents]{schema:DefinedTerm}** ([agents](cerbo:///1ed35740-a914-42a4-86c4-ad3beb1f242b)) as much as a notebook for you.

> **In plain words:** an AI assistant forgets everything when the chat ends. Cerbo gives it a long-term memory that you also own and can read: plain text files on your disk, with links and meaning that both you and the agent can search.

## Why "AI-native"?

- **Agents are first-class users.** Through [MCP](cerbo:///076f8d88-af45-40d4-b4fe-cb037e862aee) an agent gets the same powers you have: [search by words and by meaning](cerbo:///06e52215-e6c2-4445-96df-9d5367bb3f92), [SPARQL](cerbo:///5f7646e1-2d97-4372-a32f-95524627aea6) queries, [backlinks](cerbo:///1ed27336-6f65-4cd1-b878-4d918f20e998), creating and linking pages, [views](cerbo:///8a4c72d4-f29f-4a01-b85b-a215ec34090a) and [databases](cerbo:///95417a6b-6fb5-49d0-98d2-7867e21a7825).
- **The vault is the agent's memory.** What an agent learns (facts about the project, your preferences, decisions) it can save as **[memories](cerbo:///811f9743-2ba5-497e-a3ea-5c52be3e881a)** in the [vault](cerbo:///0eee6ec5-6f8b-4075-a07a-2a2562e26d42). Every later session starts with them.
- **Structure helps the agent.** Stable [links](cerbo:///91ec057e-4b8c-4603-8731-672d4e1648d7), typed [annotations](cerbo:///04b567d3-b3ab-4f91-b257-77700c0b4a5d) and the graph let an agent find "every place mentioned" exactly, not by guessing.
- **You stay in control.** Every agent change goes through a [permission level](cerbo:///8f55780c-4c6b-4f15-bb2c-bf147e2ffb3f) (read-only, approve, auto), shows as a diff, is logged, and can be undone: deletes go to the [trash](cerbo:///ccf5b563-0b29-4989-8822-a20d87165457), and history lives in [Git](cerbo:///1bcef174-7fda-4ab1-a414-fd0c5f6c9674).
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

Each name links to its page in [Concepts](cerbo:///341a2c9f-a428-4546-8abf-5b0788092ba9).

| Idea | What it means |
|------|---------------|
| **[Page](cerbo:///e3e19ec8-b687-48f4-8fba-3e258fd0e7c4)** | A Markdown file with a title and a permanent UUID. |
| **[UUID](cerbo:///9af37537-344e-44c7-a2a9-e1a53ade225c)** | A long unique ID, for example `123e4567-e89b-12d3-a456-426614174000`. It never changes, even when you rename the page. |
| **[Link](cerbo:///91ec057e-4b8c-4603-8731-672d4e1648d7)** | `[title](cerbo:///<uuid>)`. The three slashes mean "a page in this vault". |
| **[Backlinks](cerbo:///1ed27336-6f65-4cd1-b878-4d918f20e998)** | The list of pages that link *to* the current page. Cerbo computes it for you. |
| **[Folder](cerbo:///f4b2d001-939c-4446-877e-965e7003c504)** | A virtual path, such as `projects/2026`. Moving a page only changes this path. |
| **[View](cerbo:///8a4c72d4-f29f-4a01-b85b-a215ec34090a)** | An extra sidebar tree for one task. It can show any object, never moves one, and the same object can appear in many views. |
| **[Annotation](cerbo:///04b567d3-b3ab-4f91-b257-77700c0b4a5d)** | `[Text]{prefix:Type}` gives a word a type, for example a person or a place. |
| **[Database](cerbo:///95417a6b-6fb5-49d0-98d2-7867e21a7825)** | A table of typed rows (text, numbers, dates, choices, links to rows, pages and files, and more). |
| **[Canvas](cerbo:///94c100d6-d700-4c79-a7e2-49408f64db24)** | A board of cards (notes, pages, other objects) joined by arrows, stored as [JSON Canvas]{schema:DefinedTerm} so other apps can open it. |
| **[Memory](cerbo:///811f9743-2ba5-497e-a3ea-5c52be3e881a)** | A note an agent keeps about the vault or about you, stored in the vault. |
| **[Trash](cerbo:///ccf5b563-0b29-4989-8822-a20d87165457)** | Deleting moves a page to `trash/`, and you can restore it. |

> **Why UUIDs?** In most wikis a link points to a page *name*, so renaming a page breaks every link to it. Cerbo links point to the ID, so a rename is safe, for you and for agents.

## Where things live

A [vault](cerbo:///0eee6ec5-6f8b-4075-a07a-2a2562e26d42) is one folder whose name always ends in `.cerbo`, for example `my-notes.cerbo`. Kept in [Git](cerbo:///1bcef174-7fda-4ab1-a414-fd0c5f6c9674), its repository is named `my-notes.cerbo.git`, so a clone lands in a proper vault folder. Inside it:

- `cerbo.toml`: vault settings, its id and registered prefixes.
- `vault/<uuid>/page.md`: the text of each page.
- `trash/`: deleted pages, ready to restore.
- `README.md` and `AGENTS.md`: guides for people and for agents. Cerbo keeps their lists and rules up to date.
- The search index, embeddings, agent sessions and the agent change log are kept outside the vault, in your user directories.