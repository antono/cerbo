# Folder

← [Concepts](cerbo:///341a2c9f-a428-4546-8abf-5b0788092ba9)

A **[folder]{schema:DefinedTerm}** is a place in the sidebar tree where a [Page](cerbo:///e3e19ec8-b687-48f4-8fba-3e258fd0e7c4) lives. It is a *virtual path*, such as `projects/2026`.

> **In plain words:** a folder is a label that says where a note sits in the tree. Moving a note only changes that label; the file and its links stay where they are.

## Key facts

- Stored as `cerbo:virtualPath` in the page's metadata, not as real directories.
- A folder exists while a page is in it, or while it is pinned with `cerbo folder create`.
- Drag rows in the sidebar to move pages, or ask an agent (`move_page`).
- The order of rows is stored in the vault and synced with [Git]{schema:SoftwareApplication}.
- One page sits in exactly one folder. To show a page in several places, use a view.

## In the tutorial

- [1. Core Concepts](cerbo:///ef0baea4-b6b8-4511-bd35-d4d06666c2d2)
- [2. Getting Started](cerbo:///5231411a-0944-43af-ba0b-db0f663ea3ef)
