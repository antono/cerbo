# Spec Delta

## MODIFIED Requirements

### Requirement: Database layout
A database SHALL be an object of type `Database` (class `schema:Dataset`) in `vault/<uuid>/` with `meta.ttl`, an optional `schema.toml` with `[[table]]` entries (`name`, optional `class`, `[[table.column]]` with `name`, `type` defaulting to `string`, `ref` for `ref` columns, and the optional `multiple`, `unit`, `unit_iri`, `property`, `class` and `options` (a list of `{ value, iri }`) described in the database editing and database semantics specs), and one `tables/<name>.csv` per table, header first. It SHALL have no `page.md` and SHALL NOT be listed as a page.

#### Scenario: Created database
- **WHEN** a `Database` object is created
- **THEN** its folder has `meta.ttl` and no `page.md`

#### Scenario: Annotated schema
- **WHEN** `schema.toml` declares table `Hardware` with `class = "schema:Product"` and a column `GPU` with `type = "enum"`, `property = "hw:gpu"`, `class = "hw:GPU"` and `options = [{ value = "RTX 4090", iri = "hw:RTX4090" }, { value = "RX 7900 XTX" }]`
- **THEN** the database reads with that table class, that column and both options in that order

#### Scenario: Unknown attribute is kept
- **WHEN** a column in `schema.toml` has an attribute Cerbo does not know and the app edits another column of the table
- **THEN** the unknown attribute is still in `schema.toml` after the write
