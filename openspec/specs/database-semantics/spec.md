# database-semantics Specification

## Purpose

Says what a database's tables, columns and enum options mean in RDF terms, and
how its schema and rows appear in the vault's knowledge graph, so SPARQL and
agents can query rows like any other vault data.

## Requirements

### Requirement: Semantic attributes are optional prefixed names
A table's `class`, a column's `property` and `class`, an option's `iri` and a column's `unit_iri` SHALL be optional and written as a prefixed name (`hw:GPU`) resolved with the vault's prefix map and the well-known prefixes, or as a full IRI in angle brackets. A database without them SHALL read, edit and index as before.

#### Scenario: Prefixed column property
- **WHEN** `schema.toml` gives column `GPU` `property = "hw:gpu"` and `cerbo.toml` maps `hw` to `https://example.org/hw#`
- **THEN** the column's property is `https://example.org/hw#gpu`

#### Scenario: Full IRI
- **WHEN** a table has `class = "<https://schema.org/Product>"`
- **THEN** the table's class is `https://schema.org/Product`

### Requirement: Unresolvable semantic names are kept and reported
A semantic attribute whose prefix is neither in the prefix map nor well known SHALL be kept in `schema.toml` as written, shown in the column dialog with a warning naming the prefix, and left out of the graph, as an unknown prefix in an annotation is. Reading and editing the database SHALL NOT fail because of it.

#### Scenario: Unknown prefix in a property
- **WHEN** column `GPU` has `property = "zz:gpu"` and `zz` is unknown
- **THEN** the table reads and edits normally, the column dialog warns that `zz` is unknown, and the graph uses the column's default property instead

### Requirement: IRIs of rows, tables and columns
In the graph, a database `D` of vault `V` SHALL name the row with id `R` of table `T` `cerbo://V/D#row/<T>/<R>`, the default class of `T` `cerbo://V/D#table/<T>` and the default property of column `C` of `T` `cerbo://V/D#column/<T>/<C>`, with `T` and `C` percent-encoded.

#### Scenario: Row IRI
- **WHEN** table `Hardware` of database `D` has a row with id `0193…`
- **THEN** its IRI is `cerbo://V/D#row/Hardware/0193…`

#### Scenario: Name with a space
- **WHEN** column `read on` of table `books` has no `property`
- **THEN** its property is `cerbo://V/D#column/books/read%20on`

### Requirement: Rows in the graph
Each row SHALL have `rdf:type` its table's default class and, when set, the table's `class`, an `rdfs:label` with its first visible column's text when that is not empty, and one triple per non-empty value with the column's `property`, or its default property when none is set.

A row without an id SHALL be named by its position (`#row/<table>/~<n>`), which is not stable until the table has ids.

#### Scenario: Typed row
- **WHEN** table `Hardware` has `class = "schema:Product"` and a row named "Workstation"
- **THEN** the graph has the row with `rdf:type schema:Product`, `rdf:type` the table's default class and `rdfs:label "Workstation"`

#### Scenario: Empty cell
- **WHEN** a row's `VRAM` cell is empty
- **THEN** the graph has no triple for `VRAM` on that row

### Requirement: Values in the graph
A value SHALL be written by its column type: `string` `xsd:string`; `number` `xsd:decimal`, or `xsd:double` with an exponent; `bool` `xsd:boolean`; `date` `xsd:date`; `datetime` `xsd:dateTime`; `duration` `xsd:duration`; `url` an IRI; `email` a `mailto:` IRI; `ref` the row's IRI; `page` and `file` the object's IRI; `enum` the option's `iri` when set, else an `xsd:string`. A multiple cell SHALL give one triple per value.

#### Scenario: Number with an exponent
- **WHEN** a `number` cell holds `-1.5e3` and another holds `137`
- **THEN** they are `"-1.5e3"^^xsd:double` and `"137"^^xsd:decimal`

#### Scenario: Enum option with and without an IRI
- **WHEN** a `GPU` column has the options `RTX 4090` with `iri = "hw:RTX4090"` and `RX 7900 XTX` without one
- **THEN** a row with `RTX 4090` has the value `hw:RTX4090` and a row with `RX 7900 XTX` has the value `"RX 7900 XTX"`

#### Scenario: Several pages
- **WHEN** a multiple `page` cell links two pages
- **THEN** the row has two triples with the column's property, one to each page

#### Scenario: Invalid stored value
- **WHEN** a `number` cell holds `many`
- **THEN** the graph has no triple for that cell

### Requirement: Value class in the graph
When an `enum` column has a `class`, every option with an `iri` SHALL have `rdf:type` that class in the database's graph. A `class` on a `ref`, `page` or `file` column SHALL add no triple about the values.

#### Scenario: Options typed by the column class
- **WHEN** the `GPU` column has `class = "hw:GPU"` and the option `RTX 4090` has `iri = "hw:RTX4090"`
- **THEN** the graph has `hw:RTX4090 rdf:type hw:GPU`

### Requirement: Table shapes in the graph
Each table SHALL be described as a SHACL node shape `cerbo://V/D#shape/<T>` targeting the table's default class, with one property shape per column giving `sh:path` (the column's property), `sh:name` (the column name), `sh:order`, `sh:datatype` for literal types or `sh:nodeKind sh:IRI` otherwise, `sh:class` when the column has one, `sh:in` with the option values or IRIs of an `enum`, `sh:maxCount 1` unless the column is multiple, and `qudt:hasUnit` with the `unit_iri` when set.

#### Scenario: Enum column shape
- **WHEN** the shape of `Hardware` is queried
- **THEN** the property shape of `GPU` has `sh:path hw:gpu`, `sh:class hw:GPU`, `sh:in` listing `hw:RTX4090` and `"RX 7900 XTX"`, and `sh:maxCount 1`

#### Scenario: SPARQL over rows
- **WHEN** an agent runs `SELECT ?pc WHERE { ?pc hw:gpu hw:RTX4090 }`
- **THEN** the answer lists the IRIs of the rows whose `GPU` is `RTX 4090`
