# 8. Views and Databases

← [Cerbo Tutorial](cerbo:///0e360eba-5a4d-4b72-9367-054ba81520ad) · 📖 Concepts: [View](cerbo:///8a4c72d4-f29f-4a01-b85b-a215ec34090a), [Database](cerbo:///95417a6b-6fb5-49d0-98d2-7867e21a7825), [Folder](cerbo:///f4b2d001-939c-4446-877e-965e7003c504)

## Views: one sidebar per task

A [view](cerbo:///8a4c72d4-f29f-4a01-b85b-a215ec34090a) groups existing pages for one purpose, such as a trip, a project or a reading list, **without moving them** out of their [folders](cerbo:///f4b2d001-939c-4446-877e-965e7003c504). It can hold:

- **folders** that you name,
- **page references** (the same page can appear in several places),
- **[query nodes]{schema:DefinedTerm}**, which list whatever a [SPARQL](cerbo:///5f7646e1-2d97-4372-a32f-95524627aea6) query finds (up to 137 pages) and update themselves.

> **Ask the [agent](cerbo:///1ed35740-a914-42a4-86c4-ad3beb1f242b):** "Make a view *Berlin trip* with everything about the trip, grouped into Travel, Places and Budget."

In the desktop app of [Cerbo]{schema:SoftwareApplication}, switch views with the dropdown above the sidebar tree. "All notes" is the default view. In other views, **Remove from view** and `Delete` only remove the row; the page itself stays. A page's menu has **Add to view: …**.

Example query node, which lists every page that mentions a place:

```sparql
SELECT DISTINCT ?page WHERE {
  ?page schema:mentions ?m .
  ?m a schema:Place .
}
```

## Databases: tables of rows

A [database](cerbo:///95417a6b-6fb5-49d0-98d2-7867e21a7825) is a set of tables with typed columns:

| Column type | Holds |
|-------------|-------|
| `string` | text |
| `number` | numbers, such as 137 |
| `bool` | yes / no |
| `date` | a date |
| `datetime` | a date and a time |
| `duration` | a length of time |
| `url` | a web address |
| `email` | an email address |
| `enum` | one of a list of choices |
| `ref` | a row of a table |
| `page` | a link to a page (`cerbo:///<uuid>`) |
| `file` | an attachment |

Databases are stored as a schema plus [CSV]{schema:ComputerLanguage} files, so they are easy to read and to diff in [Git]{schema:SoftwareApplication}. Databases are not pages: they don't appear in the page list. You make one with **New database** and edit it in its grid; agents create and edit them with `database_create` and `database_edit`, and you can add a database to the [chat context](cerbo:///3d8e7ab8-42cb-43ca-9ed5-bf785520b176) from the tree.
