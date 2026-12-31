# Database

← [Concepts](cerbo:///341a2c9f-a428-4546-8abf-5b0788092ba9)

A **[database]{schema:DefinedTerm}** is a set of tables with typed columns, for data that fits rows better than prose: a reading list, an inventory, a budget.

> **In plain words:** a small spreadsheet that lives in your vault, and whose cells can point to notes.

## Key facts

- Column types: `string`, `number`, `bool`, `date`, `datetime`, `duration`, `url`, `email`, `enum` (one of a list), `ref` (a row of a table), `page` (a link to a [Page](cerbo:///e3e19ec8-b687-48f4-8fba-3e258fd0e7c4)) and `file` (an attachment).
- Stored as a schema plus [CSV]{schema:ComputerLanguage} files, so it is easy to read and to diff in [Git]{schema:SoftwareApplication}.
- A database is **not** a page, but it sits in the same sidebar tree. The **Show types** button above the tree filters it by type.
- You make one with **New database** and edit it in its grid. Agents read databases with `database_read` and change them with `database_create` and `database_edit`. You can add a database to the chat context from the tree.

## In the tutorial

- [8. Views and Databases](cerbo:///c4fdafb7-a0ab-4515-8060-e870a2fa2ae3)
