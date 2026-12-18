# 10. SPARQL Queries

← [Cerbo Tutorial](cerbo:///0e360eba-5a4d-4b72-9367-054ba81520ad)

SPARQL is a query language for knowledge graphs, a bit like SQL for spreadsheets. Your pages, links and annotations are all in the graph, so you can ask structured questions.

> **You don't have to write SPARQL yourself.** Ask the agent "which pages mention a place?". It writes and runs the query with its `sparql_query` tool. This page is for when you want to see or write the queries yourself, for example for view query nodes.

To run queries yourself, use the desktop console (`Ctrl+Shift+E`) or the terminal.

## Examples

```bash
# All page titles, sorted
cerbo sparql 'SELECT ?title WHERE { ?page schema:name ?title } ORDER BY ?title'

# Every place mentioned anywhere, at most 137 results
cerbo sparql 'SELECT ?page ?name WHERE {
  ?page schema:mentions ?m .
  ?m a schema:Place ; schema:name ?name
} LIMIT 137'

# Is any place mentioned at all?
cerbo sparql 'ASK { ?p schema:mentions ?x . ?x a schema:Place }'
```

## Rules

- Queries are **read-only**, so they can't break anything.
- Built-in and vault prefixes need no `PREFIX` line.
- `SELECT` returns a table, `ASK` returns `true` or `false`, and `CONSTRUCT` returns Turtle.
- Page titles are `schema:name`, and annotations are linked with `schema:mentions`.

> **Good to know:** inside the index, vault objects have absolute names such as `cerbo://<vault-id>/<uuid>`, not `cerbo:///<uuid>`. When you filter on the address of a vault-owned type, match its UUID part with `CONTAINS`.

## In the desktop console

Page addresses in the results show as titles, and a click opens the page. The console keeps your last query between runs.
