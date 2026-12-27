## MODIFIED Requirements

### Requirement: Listing an ontology's types
Listing the types of a prefix (`ontology_read`) SHALL return every class and property declared in the ontology object behind it, imported ontologies included, with label, description and parents. Classes are subjects typed `rdfs:Class` or `owl:Class`; properties are subjects typed `rdf:Property`, `owl:ObjectProperty`, `owl:DatatypeProperty` or `owl:AnnotationProperty`. A prefix with no ontology object SHALL return an empty list.

#### Scenario: Imported ontology lists its classes
- **WHEN** an agent lists the types of `foaf` in a vault with the bundled FOAF object
- **THEN** the list SHALL include the class `Person`

#### Scenario: Schema.org domains
- **WHEN** a property declares `schema:domainIncludes` and `schema:rangeIncludes`
- **THEN** its listed domain and range SHALL include those classes, as they would for `rdfs:domain` and `rdfs:range`

#### Scenario: Built-in prefix without an object
- **WHEN** an agent lists the types of `owl` and no object documents it
- **THEN** the list SHALL be empty
