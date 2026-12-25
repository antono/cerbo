# 6. Annotations

← [Cerbo Tutorial](cerbo:///0e360eba-5a4d-4b72-9367-054ba81520ad) · 📖 Concepts: [Annotation](cerbo:///04b567d3-b3ab-4f91-b257-77700c0b4a5d), [Vocabulary](cerbo:///ac3bf1f3-0282-4959-9364-898cdc283c8e), [Knowledge Graph](cerbo:///7d63f6ae-dcbb-448c-8abe-ee96f987082a)

An [annotation](cerbo:///04b567d3-b3ab-4f91-b257-77700c0b4a5d) gives a piece of text a **type**:

```markdown
[Bob]{schema:Person} works at [Acme Corp]{schema:Organization} in [Berlin]{schema:Place}.
```

> **In plain words:** the annotation adds a small label in the background saying "Berlin is a place". Later you, or an [agent](cerbo:///1ed35740-a914-42a4-86c4-ad3beb1f242b), can ask for all places, and Berlin is in the list.

In the desktop app of [Cerbo]{schema:SoftwareApplication} a known annotation is highlighted, and its type is shown in a tooltip.

> **Let the agent do it:** "Annotate the people, places and organizations on this page." In Approve mode you see the diff before it is applied.

## Prefixes

Each prefix names a [vocabulary](cerbo:///ac3bf1f3-0282-4959-9364-898cdc283c8e):

- **Built in:** `schema` ([schema.org]{schema:DefinedTermSet}), `foaf`, `dcterms`, `skos`, `rdf`, `rdfs`, `owl`, `xsd`.
- **Imported:** `cerbo import-ontology <url> --prefix ex --namespace <iri>`, after which `[Bob]{ex:Person}` works.
- **Your own:** ask an agent to create a vocabulary owned by the vault and add types to it.

Common schema.org types: `Person`, `Organization`, `Place`, `Product`, `Event`, `Book`, `CreativeWork`. This tutorial itself uses `DefinedTerm` for concepts, `SoftwareApplication` for programs and `ComputerLanguage` for languages and formats.

## Unknown prefixes

An annotation with an unknown prefix is kept as *unresolved*. It is underlined in the app and reported as a warning. After you register the prefix, rebuild the index and it becomes a real type. An annotation with no prefix (`[X]{Product}`) is kept as unresolved too, but it never resolves, so always write the prefix.

## What Cerbo stores

Each annotation becomes a fact in the [knowledge graph](cerbo:///7d63f6ae-dcbb-448c-8abe-ee96f987082a): "this page mentions something named Berlin, and that something is a Place". Its position in the text (line and column) is stored too. To query these facts directly, see [10. SPARQL Queries](cerbo:///67942c2b-43a1-4b20-9445-4f2dcb658212) (Advanced).

> ⚠️ Annotations inside code blocks are extracted as well, so the examples on this page also appear in the graph.
