# Page

← [Concepts](cerbo:///341a2c9f-a428-4546-8abf-5b0788092ba9)

A **[page]{schema:DefinedTerm}** is a note in a [Vault](cerbo:///0eee6ec5-6f8b-4075-a07a-2a2562e26d42): [Markdown]{schema:ComputerLanguage} text with a title and a permanent ID.

> **In plain words:** a page is one note. You write it as ordinary text, and [Cerbo]{schema:SoftwareApplication} keeps track of its title, where it sits and what it links to.

## Key facts

- Stored as `vault/<uuid>/page.md` (the text) plus `meta.ttl` (title, dates, folder) and `annotations.ttl` (extracted annotations).
- Identified by a UUID, not by its title, so renaming never breaks links.
- Supports Markdown tables, code blocks, images and [Mermaid]{schema:ComputerLanguage} diagrams.
- Created with `Ctrl+N` in the app, by an agent (`create_page`), or with `cerbo page create`.
- Deleting a page moves it to the trash.

## In the tutorial

- [1. Core Concepts](cerbo:///ef0baea4-b6b8-4511-bd35-d4d06666c2d2)
- [2. Getting Started](cerbo:///5231411a-0944-43af-ba0b-db0f663ea3ef)
