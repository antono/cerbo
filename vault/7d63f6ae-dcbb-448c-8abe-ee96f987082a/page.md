# Knowledge Graph

← [Concepts](cerbo:///341a2c9f-a428-4546-8abf-5b0788092ba9)

The **[knowledge graph]{schema:DefinedTerm}** is the network of facts [Cerbo]{schema:SoftwareApplication} builds from your vault: every [Page](cerbo:///e3e19ec8-b687-48f4-8fba-3e258fd0e7c4), its title, its links and its annotations.

> **In plain words:** your notes are the text; the graph is the map of how they connect. "This page links to that one", "this page mentions a place called Berlin". The map lets you, and agents, answer questions exactly instead of by guessing.

## Key facts

- Built from [RDF]{schema:ComputerLanguage} (a standard format for facts written as *subject, predicate, object*), using [schema.org]{schema:DefinedTermSet} and other vocabularies.
- Kept in a local index outside the vault, rebuilt automatically when files change.
- Powers backlinks, view query nodes and [SPARQL]{schema:ComputerLanguage} queries.
- Page titles are `schema:name`, and annotations are linked with `schema:mentions`.

## In the tutorial

- [1. Core Concepts](cerbo:///ef0baea4-b6b8-4511-bd35-d4d06666c2d2)
- [6. Annotations](cerbo:///ad5a3acc-9733-4d25-a28d-46a661680af7)
- [10. SPARQL Queries](cerbo:///67942c2b-43a1-4b20-9445-4f2dcb658212)
