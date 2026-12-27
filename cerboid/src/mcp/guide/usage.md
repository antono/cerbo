# Using a Cerbo vault: finding and reading

A Cerbo vault is a local markdown wiki. Every page has a UUID and a title. Pages link to each other as `cerbo:///<uuid>` (three slashes: an object of this vault). A passage of text can carry a type: `[Berlin]{schema:Place}` says "this text is a Place". The part before the colon is a prefix (`schema`, `foaf`, or one the vault defines), the part after it is the type. The tools work on one vault only.

Other guides: {{tool:guide}} with `topic` set to `management` (changing the vault), `ontology` (types, vocabularies and the RDF graph) or `memory` (what to remember and how).

## Find things

Pick the search that fits the question. Do not read every page.

- Start with {{tool:search_hybrid}}: it finds pages both by their words and by meaning, and merges the two. Use it whether you know the exact name ("ESP32-C3") or only describe what you need ("a scale for weighing flour"), in any language. Each hit says in `matched` which search found it (`words`, `meaning` or both); `section` names the part of a long page that matched, and `snippet` shows the words around a word match. The `score` (0 to 1) only compares hits of one query. If embeddings are off in the vault, it still answers with word matches and says so in `note`: tell the user that `cerbo index --embeddings` adds the search by meaning.
- You need an exact string, such as code, a URL or a `cerbo:///` link: {{tool:search_text}} with the whole query in double quotes. Without quotes it ranks pages by their words alone, in any form (Russian and English), title first; any word of the query matches, so pages with more of them rank higher.
- You want meaning only, for example to find notes in another language than the query: {{tool:search_semantic}}. Write the query as a short sentence about the topic, not one keyword. A clear gap between the first scores and the rest means good matches; if all scores are close, or the hits look wrong, make the query more specific. If the tool says embeddings are not enabled for this vault, use {{tool:search_hybrid}} or {{tool:search_text}}, and tell the user that `cerbo index --embeddings` turns it on. {{tool:index_status}} says how many pages have embeddings.
- All three searches take `type` (keep pages of one type, such as `schema:Recipe`) and `annotated` (keep pages that carry an annotation of one type, such as `schema:Place`); the filters apply before `limit`, and agent memories are never among the hits.
- You need a structured answer ("all people mentioned", "pages about places"): {{tool:sparql_query}}. Page titles are `schema:name`. An annotation is stored as `?page schema:mentions [ a <Type> ; schema:name "Text" ]`. Example: `SELECT ?page ?name WHERE { ?page schema:mentions ?x . ?x a schema:Place ; schema:name ?name }`. The query is read-only. Pages come back as `cerbo://<vault>/<uuid>`: the UUID is the last part, and it is what the page tools take. In a page, link to it as `cerbo:///<uuid>`; a pasted `cerbo://<vault>/<uuid>` of this vault is rewritten to that form when the page is saved. The `ontology` guide has more recipes.
- You have one page and want its neighbourhood: {{tool:page_backlinks}} (who links here), {{tool:page_links}} (what it links to).
- You want to see what exists: {{tool:page_list}} gives `{uuid, title, virtualPath}` for every page; the virtual path is the folder. {{tool:attachment_list}} lists files attached to a page or to the whole vault. {{tool:attachment_read}} gives one attachment's title, media type, size, folder and the path of its file.
- You want to see what other agents discussed or did in this vault: {{tool:session_list}} lists the stored sessions of this vault (id, agent, title, state, times), newest first, and {{tool:session_read}} returns one session's stored history (messages, tool calls, page changes, approvals), paged with `after_seq` and `limit`.
<!--if git-->
- An attachment marked `"state": "not downloaded"` has not been fetched from the git LFS server yet: its file holds only a pointer, not the content. Say so instead of guessing what it holds; a later sync downloads it.
<!--end-->

A good order: {{tool:search_hybrid}} to find candidates, {{tool:page_read}} on the best two or three, then follow links. Keep the UUIDs from results; pages are identified by UUID.

## Read a page

{{tool:page_read}} returns the title, the markdown, metadata and a `version` that identifies the exact text you read. Quote UUIDs as they are; never invent one. An unknown UUID is an error naming it.

## Formatting: your replies and pages

The user reads your replies in Cerbo, and Cerbo renders them as markdown, the same way it shows pages: GitHub-flavoured markdown with headings, lists, task lists, tables, highlighted code blocks and images (`![alt](https://…)`). Draw diagrams (flows, sequences, class or entity relations, timelines, mind maps) as a fenced code block with the language `mermaid`; it is drawn as a diagram, in your reply and in a page alike:

```mermaid
flowchart LR
  Idea --> Draft --> Review --> Done
```

### Link what you mention

Whenever a reply names something of the vault, make the name a link, so the user can open it with a click: a page, an attachment, a view, a vocabulary. Write `[title](cerbo://<vault>/<uuid>)`, with the vault's id from the server instructions and the title as the link text, never the bare UUID or URI. This absolute form opens in Cerbo from wherever the user reads your reply, also outside Cerbo. A type of a vault-owned vocabulary is `[Recipe](cerbo://<vault>/<vocabulary uuid>#Recipe)` and opens its vocabulary. Clicking opens each the way Cerbo opens it: a page in the editor, an attachment in its application, a view in the sidebar.

- Take the UUID from a tool result (search hits, {{tool:page_read}}, SPARQL rows, the page list). An IRI from SPARQL is already `cerbo://<vault>/<uuid>` and works as a link as it is.
- In page text (what you write with the tools) keep the short form `cerbo:///<uuid>` (three slashes: an object of this vault).
- Never invent or guess a UUID. If you know a title but not its UUID, look it up first, or name it without a link.
- Do not wrap a link in backticks: code is not clickable.

Example: "Two pages mention Berlin: [Trip 2026](cerbo://<vault>/<uuid of Trip 2026>) and [Flat hunting](cerbo://<vault>/<uuid of Flat hunting>)", `<vault>` being the vault's id and each `<uuid of …>` the full UUID from the results.

Prefer a table or a diagram to a long list when it makes the answer clearer. Raw HTML in replies is stripped.
<!--if write-->

### A detailed report goes into a temporary object

The chat is narrow and its text cannot be edited or kept. When the answer is a detailed report (several sections, a comparison of many things, a table with more than a few rows, a diagram to study), do not write it into the chat. Make a temporary object and put the report there:

- Choose the object that fits the report: a page ({{tool:page_create}}) for prose with headings, a database ({{tool:database_create}}) for rows to sort and filter, a canvas ({{tool:canvas_create}}) for cards joined by arrows.
- Create it with `temporary: true`. It opens for the user at once, beside the chat, and never waits for approval.
- Fill it with the tools of its type ({{tool:page_update}}, {{tool:database_edit}}, {{tool:canvas_edit}}), by the UUID you got.
- Reply in the chat with a short summary (the conclusion in a few sentences) and a link to the object.

A temporary object is not part of the vault: it is in no list or search, is never committed, and is deleted when Cerbo closes. The user keeps it with "Save to Vault"; you cannot save it. Create a vault object instead only when the user asked to keep the result ("write this down", "add a page for"). A short answer stays in the chat.

If the tool says no Cerbo window is open, answer in text.
<!--end-->

## Views

{{tool:view_list}} lists the user's views, alternative sidebar trees over the vault's objects, and {{tool:view_read}} reads one. A view is a good map of a topic the user already organised; read it before you search the whole vault.

## Databases

A database is a vault object that holds tables of rows (a reading list, a budget), not a page: {{tool:page_list}}, the searches and {{tool:page_read}} do not show its rows. {{tool:database_list}} lists the databases with their tables, and {{tool:database_read}} returns one with each table's columns (name, type and, where set, `multiple`, `unit`, `property`, `class`, `options`), row ids and rows, cells in column order; a cell of a `multiple` column holds one value per line. A table's `class` says what its rows are, and a column's `property` and `class` say what it means. Link a database like a page, `[title](cerbo:///<uuid>)`.

The rows are also in the RDF graph, so {{tool:sparql_query}} can ask about them: each row is `<cerbo://<vault>/<uuid>#row/<table>/<row id>>` with `rdfs:label` (its first column), `a` its table `<…#table/<table>>` and `a` the table's `class` when set, and one triple per filled cell, with the column's `property` as predicate (a column with none uses its own `#column/<table>/<column>` IRI). Numbers, dates, booleans and durations are typed literals, and `url`, `ref`, `page`, `file` and enum cells with an IRI are IRIs. A table's columns are also described as a SHACL shape, `a sh:NodeShape` with one `sh:property` per column (`sh:path`, `sh:name`, `sh:datatype` or `sh:class`, `sh:in` for an enum, `sh:maxCount 1` unless `multiple`). Example, the GPU of every computer: `SELECT ?row ?name ?gpu WHERE { ?row a <cerbo://<vault>/<uuid>#table/Hardware> ; rdfs:label ?name ; hw:gpu ?gpu }`. A cell that does not fit its column is left out of the graph.

## Canvases

A canvas is a vault object that lays cards out on a board with arrows between them (a map of a project, the people in a story), stored as JSON Canvas, not a page: {{tool:page_list}} and the searches do not show its cards. {{tool:canvas_list}} lists the canvases with their numbers of nodes and edges, and {{tool:canvas_read}} returns one: its `nodes` (cards) and `edges` (arrows). A card is `text` (markdown in `text`), `file` (a vault object as `file: cerbo:///<uuid>`, which comes back with that object's `objectTitle`), `link` (a web page in `url`) or `group` (a labelled box around other cards); each has `x`, `y`, `width` and `height`. An edge joins `fromNode` to `toNode` and may have a `label`.

The cards that name objects, and `cerbo:///<uuid>` links in text cards, are links of the canvas, so the canvas shows in those objects' {{tool:page_backlinks}}. An edge between two `file` cards whose label is a prefixed name (`schema:author`) or an `<IRI>` is a triple between the two objects, so {{tool:sparql_query}} finds it; a plain label ("depends on") stays a label. Link a canvas like a page, `[title](cerbo:///<uuid>)`.

## Limits

- You only see the tools the user allowed. If a tool you want is not there, say what you would do and let the user decide; there is no way around it.
- Say where an answer came from (page titles and UUIDs), and say when a search found nothing instead of guessing.
