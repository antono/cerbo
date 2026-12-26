# Annotation

← [Concepts](cerbo:///341a2c9f-a428-4546-8abf-5b0788092ba9)

An **[annotation]{schema:DefinedTerm}** gives a piece of text a type: `[Berlin]{schema:Place}`.

> **In plain words:** a small label in the background saying "Berlin is a place". Later you, or an agent, can ask for every place, and Berlin is in the list.

## Key facts

- Syntax: `[Text]{prefix:Type}`, for example `[Bob]{schema:Person}`.
- Each annotation becomes a fact in the [Knowledge Graph](cerbo:///7d63f6ae-dcbb-448c-8abe-ee96f987082a): "this [Page](cerbo:///e3e19ec8-b687-48f4-8fba-3e258fd0e7c4) mentions something named Berlin, which is a Place".
- Built-in prefixes: `schema`, `foaf`, `dcterms`, `skos`, `rdf`, `rdfs`, `owl`, `xsd`. A prefix is always required; most annotations use `schema`, which is [schema.org]{schema:DefinedTermSet}.
- An unknown prefix is kept as *unresolved* and underlined until it is registered.
- In the app, known annotations are highlighted, with the type in a tooltip.
- Ask an agent: "Annotate the people and places on this page."

## In the tutorial

- [6. Annotations](cerbo:///ad5a3acc-9733-4d25-a28d-46a661680af7)
