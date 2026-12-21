# 10. SPARQL Queries

← [Cerbo Tutorial](cerbo:///0e360eba-5a4d-4b72-9367-054ba81520ad) · 📖 Concepts: [SPARQL](cerbo:///5f7646e1-2d97-4372-a32f-95524627aea6), [Knowledge Graph](cerbo:///7d63f6ae-dcbb-448c-8abe-ee96f987082a), [Annotation](cerbo:///04b567d3-b3ab-4f91-b257-77700c0b4a5d)

[SPARQL](cerbo:///5f7646e1-2d97-4372-a32f-95524627aea6) is a query language for knowledge graphs, a bit like [SQL]{schema:ComputerLanguage} for spreadsheets. Your pages, [links](cerbo:///91ec057e-4b8c-4603-8731-672d4e1648d7) and [annotations](cerbo:///04b567d3-b3ab-4f91-b257-77700c0b4a5d) are all in the [knowledge graph](cerbo:///7d63f6ae-dcbb-448c-8abe-ee96f987082a), stored as [RDF]{schema:ComputerLanguage}, so you can ask structured questions.

> **You don't have to write SPARQL yourself.** Ask the [agent](cerbo:///1ed35740-a914-42a4-86c4-ad3beb1f242b) "which pages mention a place?". It writes and runs the query with its `sparql_query` tool. This page is for when you want to see or write the queries yourself, for example for [view](cerbo:///8a4c72d4-f29f-4a01-b85b-a215ec34090a) query nodes.

To run queries yourself, use the desktop console of [Cerbo]{schema:SoftwareApplication} (`Ctrl+Shift+E`) or the terminal.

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
- Built-in and vault prefixes ([vocabularies](cerbo:///ac3bf1f3-0282-4959-9364-898cdc283c8e)) need no `PREFIX` line.
- `SELECT` returns a table, `ASK` returns `true` or `false`, and `CONSTRUCT` returns [Turtle]{schema:ComputerLanguage}.
- Page titles are `schema:name`, and annotations are linked with `schema:mentions`.

> **Good to know:** inside the index, vault objects have absolute names such as `cerbo://<vault-id>/<uuid>`, not `cerbo:///<uuid>`. When you filter on the address of a vault-owned type, match its UUID part with `CONTAINS`.

## In the desktop console

Page addresses in the results show as titles, and a click opens the page. The console keeps your last query between runs.

## Try it on this vault

Every program mentioned in the tutorial, and the pages that mention it:

```sparql
SELECT ?name (COUNT(DISTINCT ?page) AS ?pages) WHERE {
  ?page schema:mentions ?m .
  ?m a schema:SoftwareApplication ; schema:name ?name
} GROUP BY ?name ORDER BY DESC(?pages)
```
