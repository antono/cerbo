# Backlinks

← [Concepts](cerbo:///341a2c9f-a428-4546-8abf-5b0788092ba9)

**[Backlinks]{schema:DefinedTerm}** are the pages that link *to* the page you are on: every [Link](cerbo:///91ec057e-4b8c-4603-8731-672d4e1648d7), seen from the other end.

> **In plain words:** a link says "see that note". Backlinks answer "which notes point here?". You get two-way navigation without ever writing the return link.

## Key facts

- Not stored in your files: computed from the [Knowledge Graph](cerbo:///7d63f6ae-dcbb-448c-8abe-ee96f987082a), so they are always current, even after a `git pull`.
- Shown in the **Links** tab of the right sidebar of the desktop app of [Cerbo]{schema:SoftwareApplication}.
- [Views](cerbo:///8a4c72d4-f29f-4a01-b85b-a215ec34090a) that hold the page are listed too, with a view icon.
- Agents use the `page_backlinks` tool, and the CLI has `cerbo page backlinks <uuid>`.
- Example: every concept page links to [Concepts](cerbo:///341a2c9f-a428-4546-8abf-5b0788092ba9), so the backlinks of [Concepts](cerbo:///341a2c9f-a428-4546-8abf-5b0788092ba9) list them all.

## In the tutorial

- [4. Links and Backlinks](cerbo:///012a4b34-4545-4f27-ada7-e0756c95dcdf)