# 8. Views and Databases

← [Cerbo Tutorial](cerbo:///0e360eba-5a4d-4b72-9367-054ba81520ad)

## Views: one sidebar per task

A view groups existing pages for one purpose, such as a trip, a project or a reading list, **without moving them**. It can hold:

- **folders** that you name,
- **page references** (the same page can appear in several places),
- **query nodes**, which list whatever a SPARQL query finds (up to 137 pages) and update themselves.

> **Ask the agent:** "Make a view *Berlin trip* with everything about the trip, grouped into Travel, Places and Budget."

In the desktop app, switch views with the dropdown above the sidebar tree. "All notes" is the default view. In other views, **Remove from view** and `Delete` only remove the row; the page itself stays. A page's menu has **Add to view: …**.

Example query node, which lists every page that mentions a place:

```sparql
SELECT DISTINCT ?page WHERE {
  ?page schema:mentions ?m .
  ?m a schema:Place .
}
```

## Databases: tables of rows

A database is a set of tables with typed columns:

| Column type | Holds |
|-------------|-------|
| `string` | text |
| `number` | numbers, such as 137 |
| `bool` | yes / no |
| `date` | a date |
| `ref` | a row of another table |
| `page` | a link to a page (`cerbo:///<uuid>`) |

Databases are stored as a schema plus CSV files, so they are easy to read and to diff in Git. Databases are not pages: they don't appear in the page list. Agents create and edit them with `database_create` and `database_edit`, and you can add a database to the chat context from the tree.
