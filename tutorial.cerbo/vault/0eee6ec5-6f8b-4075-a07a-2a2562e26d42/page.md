# Vault

← [Concepts](cerbo:///341a2c9f-a428-4546-8abf-5b0788092ba9)

A **[vault]{schema:DefinedTerm}** is one [Cerbo]{schema:SoftwareApplication} knowledge base: a folder on your disk that holds your pages, databases, views, vocabularies and agent memories.

> **In plain words:** a vault is like a notebook. You can have several, for example one for work and one for home, and each one is a plain folder you can copy, back up or put in [Git]{schema:SoftwareApplication}.

## Key facts

- On disk: one folder whose name always ends in `.cerbo`, such as `my-notes.cerbo`. Its Git repository is `my-notes.cerbo.git`.
- Inside: `cerbo.toml` (settings, the vault id, registered prefixes), `vault/<uuid>/` (one folder per object), `trash/` (deleted objects), `README.md` and `AGENTS.md` (guides).
- Every vault has a permanent **id**. Objects of the vault are named `cerbo://<vault-id>/<uuid>` outside it, and `cerbo:///<uuid>` inside it.
- The search index, embeddings and agent sessions are kept **outside** the vault, in your user cache and data directories. They can always be rebuilt.
- Create one with `cerbo init "My Notes"` (makes `./my-notes.cerbo`) or `cerbo vault create "My Notes"` (puts it in the vault storage), clone one with `cerbo vault clone <url>`, register one with `cerbo vault add`, and open one in the app with `Ctrl+O`.
- Renaming a vault (`cerbo vault rename`, or **Vault info** in the app) renames its folder too. A vault inside a code project's repository keeps its folder name.
- An agent connected through MCP sees exactly **one** vault.

## In the tutorial

- [1. Core Concepts](cerbo:///ef0baea4-b6b8-4511-bd35-d4d06666c2d2)
- [2. Getting Started](cerbo:///5231411a-0944-43af-ba0b-db0f663ea3ef)