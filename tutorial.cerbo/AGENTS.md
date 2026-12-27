<!-- cerbo:begin -->
# Working in this Cerbo vault

This folder is a Cerbo vault: Markdown pages with RDF metadata, each page
stored under its UUID. A vault folder is named `<name>.cerbo` and its git
repository `<name>.cerbo.git` (a vault inside another repository is exempt);
`cerbo vault rename` renames the vault and its folder together.

## Layout

- `cerbo.toml` - the vault's id and its ontology prefixes (`[prefixes.*]`).
- `vault/<uuid>/` - one folder per object. A page has `page.md` (its text),
  `meta.ttl` (title, type and folder) and `annotations.ttl` (annotations
  taken from the text). Attachments sit in their own object folders; a
  database holds `schema.toml` and `tables/*.csv`, a canvas `canvas.json`, a
  view `view.toml`, a vocabulary `ontology.ttl`.
- `trash/<timestamp>-<uuid>/` - deleted objects, one folder per deletion
  holding the object's files unchanged, until someone restores or removes
  them.
- `cerbo/` - a local tree of symbolic links by title, rebuilt by
  `cerbo symlink`; it is not part of the vault data.
- `README.md` and `AGENTS.md` - guides. Cerbo rewrites only the text between
  its `cerbo:begin` and `cerbo:end` markers.

## Memory

What an agent remembers about this vault is kept here too, as Memory
objects (`rdf:type cerbo:AgentMemory`, in the folder `Agent memory`), so it
travels with the vault. Read and change them with the Cerbo MCP memory tools
(`memory_list`, `memory_read`, `memory_create`, `memory_update`, `memory_delete`), not by hand.

## Links

Pages link to each other with `cerbo:///<uuid>`, for example
`[Groceries](cerbo:///<uuid>)`. Folders and titles live in `meta.ttl`, so a
rename or a move never breaks a link.

## Changing the vault

Change the vault through the `cerbo` command line tool (run `cerbo --help`)
or the Cerbo MCP tools (`cerbo mcp`), not by editing files under `vault/` by
hand. They keep `meta.ttl`, `annotations.ttl`, the search index and
`README.md` in step; a hand edit leaves them out of date.

## Commits

Cerbo writes its own commit messages, with `Cerbo-*` trailers naming the
objects that changed. The format is described in the COMMIT MESSAGES
section of the cerbo manual (`man cerbo`). Do not write `Cerbo-*`
trailers yourself.
<!-- cerbo:end -->
