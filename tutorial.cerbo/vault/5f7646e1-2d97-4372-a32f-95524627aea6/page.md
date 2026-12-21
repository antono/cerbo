# SPARQL

← [Concepts](cerbo:///341a2c9f-a428-4546-8abf-5b0788092ba9)

**[SPARQL]{schema:ComputerLanguage}** is the query language of the [Knowledge Graph](cerbo:///7d63f6ae-dcbb-448c-8abe-ee96f987082a). It answers structured questions such as "every page that mentions a place". 🔴 *Advanced.*

> **In plain words:** SPARQL is to a knowledge graph what [SQL]{schema:ComputerLanguage} is to a spreadsheet. Usually you don't write it yourself: ask the agent, and it writes and runs the query for you.

## Key facts

- Read-only, so a query can't break anything.
- Run queries in the desktop console (`Ctrl+Shift+E`) or with `cerbo sparql '…'`. Agents use the `sparql_query` tool.
- Built-in and vault prefixes need no `PREFIX` line.
- Each [Annotation](cerbo:///04b567d3-b3ab-4f91-b257-77700c0b4a5d) appears as `schema:mentions`, and page titles as `schema:name`.
- Also powers the query nodes of a [View](cerbo:///8a4c72d4-f29f-4a01-b85b-a215ec34090a).

```sparql
SELECT DISTINCT ?page WHERE { ?page schema:mentions ?m . ?m a schema:Place }
```

## In the tutorial

- [10. SPARQL Queries](cerbo:///67942c2b-43a1-4b20-9445-4f2dcb658212)
