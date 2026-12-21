# Link

← [Concepts](cerbo:///341a2c9f-a428-4546-8abf-5b0788092ba9)

A **[link]{schema:DefinedTerm}** connects one [Page](cerbo:///e3e19ec8-b687-48f4-8fba-3e258fd0e7c4) to another by its [UUID](cerbo:///9af37537-344e-44c7-a2a9-e1a53ade225c): `[title](cerbo:///<uuid>)`.

> **In plain words:** a link points to the note's permanent ID, not to its name. You can rename or move the note and the link still works.

## Key facts

- The three slashes in `cerbo:///` mean "an object of this vault".
- The long form `cerbo://<vault-id>/<uuid>` is used by the index, [SPARQL]{schema:ComputerLanguage} and agents. Saved into a page of the same vault, it is rewritten to the short form.
- The long form opens from any application: on Linux the desktop app handles `cerbo:` links, so a link an agent prints in a terminal opens the page.
- The editor completes titles while you type a link, and agents write every page they name as a link.
- A link to a UUID that doesn't exist, or whose page is in the [Trash](cerbo:///ccf5b563-0b29-4989-8822-a20d87165457), is a **[broken link]{schema:DefinedTerm}**.
- Every link also becomes a fact in the [Knowledge Graph](cerbo:///7d63f6ae-dcbb-448c-8abe-ee96f987082a).

## In the tutorial

- [4. Links and Backlinks](cerbo:///012a4b34-4545-4f27-ada7-e0756c95dcdf)