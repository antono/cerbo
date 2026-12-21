# UUID

← [Concepts](cerbo:///341a2c9f-a428-4546-8abf-5b0788092ba9)

A **[UUID]{schema:DefinedTerm}** (universally unique identifier) is the permanent ID of every object in [Cerbo]{schema:SoftwareApplication}: every [Page](cerbo:///e3e19ec8-b687-48f4-8fba-3e258fd0e7c4), database, view and vocabulary.

> **In plain words:** a UUID is like a passport number for a note. The note can change its name or move to another folder, and its number stays the same, so everything that points to it still works.

## Key facts

- It looks like `123e4567-e89b-12d3-a456-426614174000`.
- Links use the UUID, never the title, so **renaming never breaks a link**.
- Each object lives in `vault/<uuid>/` on disk.
- You rarely type UUIDs: the editor completes titles, and agents copy UUIDs from their tool results.

## In the tutorial

- [1. Core Concepts](cerbo:///ef0baea4-b6b8-4511-bd35-d4d06666c2d2)
- [4. Links and Backlinks](cerbo:///012a4b34-4545-4f27-ada7-e0756c95dcdf)
