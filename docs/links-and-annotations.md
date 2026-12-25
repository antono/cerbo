# Links and annotations

## Links: `cerbo:///<uuid>`

Every object has a permanent UUID, and links point at it, so renaming a page
never breaks a link:

```markdown
Check out [this page](cerbo:///123e4567-e89b-12d3-a456-426614174000) for details.
```

The three slashes mean "an object of this vault" (an empty authority, as in
`file:///`). Outside the vault's files, objects have absolute names,
`cerbo://<vault>/<uuid>`, where `<vault>` is the id in `cerbo.toml`:
the semantic index, `cerbo sparql` and the MCP tools use them, and a page saved
with such a link to its own vault gets it rewritten to `cerbo:///<uuid>`. A
link to another vault is kept as written; the desktop app shows it but cannot
open it yet. The forms `cerbo://<uuid>` and `cerbo://objects/<uuid>` of older
versions are not links. Agents connected over MCP are told the vault's id and
write the objects they name in replies as `cerbo://<vault>/<uuid>`, which opens
in the desktop app from any application (see
[desktop.md](desktop.md#links-from-other-applications)). A link to a
UUID that does not exist (or was moved to the trash) is a **broken link**: it is
reported, and nothing is created for it.

Backlinks are not stored in the vault. They are a query over the semantic
index in the user cache: the objects whose links cite X (pages, canvases)
and the views that list it are X's backlinks
([storage.md](storage.md#the-semantic-index-outside-the-vault)).

Titles are resolved by reading the vault's `meta.ttl` files; there is no title
index on disk to fall out of date. The desktop editor offers title completion
when you type a link.

## Annotations: `[Text]{prefix:Type}`

Cerbo supports HackMD-style semantic annotations:

```markdown
[Bob]{schema:Person} works at [Acme Corp]{schema:Organization}.
```

They are extracted into the object's `annotations.ttl`, as entities the page
mentions, using the standard schema.org vocabulary:

```turtle
<cerbo:///<uuid>> schema:mentions _:m0 .
_:m0 schema:name "Bob" ;
	a schema:Person ;
	cerbo:position "1:0" .
```

- The prefixes `schema`, `foaf`, `dcterms`, `skos`, `rdf`, `rdfs`, `owl` and
  `xsd` are built in.
- Other prefixes are registered per vault with
  `cerbo import-ontology <url> --prefix ex --namespace <iri>`; they are stored
  in the `[prefixes.*]` tables of the vault's `cerbo.toml`.
- An annotation with an unknown prefix (or no prefix, as in `[X]{Product}`) is
  kept as `cerbo:unresolvedType "prefix:Type"` and reported as a warning. Once
  the prefix is registered, `cerbo index` turns it into a real type.
- `cerbo:position` is `"line:column"`: the 1-based line and 0-based column of
  the opening `[`.

In the desktop app a resolved annotation renders highlighted with its type in
a tooltip; an unresolved one is underlined.

## Querying them

Annotations and links are part of the vault's knowledge graph and can be
queried with `cerbo sparql` or the desktop SPARQL console:

```bash
cerbo sparql 'SELECT ?page ?name WHERE { ?page schema:mentions ?m . ?m a schema:Place ; schema:name ?name }'
cerbo search "museums" --annotated schema:Place     # semantic search restricted by annotation
```

The exact file format is in [storage.md](storage.md#annotationsttl-turtle-rdf).
