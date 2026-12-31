# Canvas

← [Concepts](cerbo:///341a2c9f-a428-4546-8abf-5b0788092ba9)

A **[canvas]{schema:DefinedTerm}** is a board of cards joined by arrows: a map of a project, a mind map, or ideas laid out in space.

> **In plain words:** a pinboard. You pin notes, links and scraps of text to it and draw strings between them. The notes themselves stay where they are.

## Key facts

- Cards hold text, an object of the [Vault](cerbo:///0eee6ec5-6f8b-4075-a07a-2a2562e26d42) (a [Page](cerbo:///e3e19ec8-b687-48f4-8fba-3e258fd0e7c4), a [Database](cerbo:///95417a6b-6fb5-49d0-98d2-7867e21a7825) and so on) or a web link.
- You make one with **New canvas**. It opens in **view mode**, where you pan and zoom. `Ctrl+E` or the floating button switches to **edit mode**, where you add, move, resize, connect and delete cards.
- Every object on the board, and every link in its text cards, counts as a link, so the canvas shows up in their [Backlinks](cerbo:///1ed27336-6f65-4cd1-b878-4d918f20e998).
- Stored as [JSON Canvas]{schema:DefinedTerm} in `canvas.json`, an open format other apps can read. Importing an [Obsidian]{schema:SoftwareApplication} vault brings its boards along.
- An [Agent](cerbo:///1ed35740-a914-42a4-86c4-ad3beb1f242b) reads canvases with `canvas_read` and changes them with `canvas_create` and `canvas_edit`.

## In the tutorial

- [8. Views and Databases](cerbo:///c4fdafb7-a0ab-4515-8060-e870a2fa2ae3)
