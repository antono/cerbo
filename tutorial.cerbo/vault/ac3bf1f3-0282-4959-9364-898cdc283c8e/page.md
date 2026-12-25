# Vocabulary

← [Concepts](cerbo:///341a2c9f-a428-4546-8abf-5b0788092ba9)

A **[vocabulary]{schema:DefinedTerm}** (an [ontology]{schema:DefinedTerm}) is a named set of types, such as `Person`, `Place` or `Book`, that an [Annotation](cerbo:///04b567d3-b3ab-4f91-b257-77700c0b4a5d) can use. Its **[prefix]{schema:DefinedTerm}** is the part before the colon in `schema:Place`.

> **In plain words:** a vocabulary is the list of labels you are allowed to stick on things. [schema.org]{schema:DefinedTermSet} is a big shared list. You can also make your own small list, for example of hardware types.

## Key facts

- **Built in:** `schema` (schema.org), `foaf` ([FOAF]{schema:DefinedTermSet}), `dcterms` ([Dublin Core]{schema:DefinedTermSet}), `skos` ([SKOS]{schema:DefinedTermSet}), `rdf`, `rdfs`, `owl`, `xsd`.
- **Imported:** `cerbo import-ontology <url> --prefix ex --namespace <iri>`. When an agent asks to import one, it waits for your approval in `approve` mode and applies at once in `auto`.
- **Your own:** an agent can create a vocabulary owned by the vault (`ontology_create`) and add types to it (`ontology_add_type`), after checking what exists (`ontology_list`, `ontology_read`).
- Types from vocabularies become types in the [Knowledge Graph](cerbo:///7d63f6ae-dcbb-448c-8abe-ee96f987082a).

## In the tutorial

- [6. Annotations](cerbo:///ad5a3acc-9733-4d25-a28d-46a661680af7)