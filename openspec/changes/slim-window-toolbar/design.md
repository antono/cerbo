# Design

## D1. Where the page menu goes

The page menu entries become the first group of ⋯, shown only while a page
is open. ⋯ is already the "everything else" menu on every width, so this
works the same on a phone and a desktop.

The unsaved dot becomes a badge on ⋯. It keeps `data-testid="toolbar-save-dot"`.

## D2. Which page is open

The toolbar no longer says which page is open. The tree selection does.
`document.title` becomes `<title> — <vault>`, or just `<vault>` with no page
open. That feeds the OS window list, and e2e reads it.

## D3. One git dialog

`CommitDialog.svelte` becomes the Commit & sync dialog. Its state comes from
`gitState.status`:

| changes | remote | primary          | secondary   |
|---------|--------|------------------|-------------|
| yes     | yes    | Commit & sync    | Commit only |
| yes     | no     | Commit           | –           |
| no      | yes    | Sync             | –           |
| no      | no     | – (Vault info link) | –        |

Commit & sync commits, closes the dialog, then calls `runSync`. Sync reports
in the remote-changes notice, as it does today.

`runSync` checks `gitState.status` first. If the active vault has changes,
it opens this dialog and does not call the daemon. An "uncommitted" refusal
that races through also opens the dialog for the active vault. The
"Commit first" notice is left only for another vault.

## D4. Size breakdown

`DiskUsage` gains fields. Files under `vault/<uuid>/` are sorted into
buckets:

- `pages`: `page.md`.
- `metadata`: `meta.ttl` and `annotations.ttl`.
- `structured`: the view file, `schema.toml` and `tables/*.csv`.
- `attachments`: everything else (the LFS paths).

Folder blocks count as metadata. Inside the git directory, `lfs/` is counted
apart as `lfs`, and `git` keeps meaning the whole git directory. `other` is
whatever is left of `total`: `cerbo.toml`, the guides, and the `cerbo/` links.

The bar is a single `div` of flex segments, each with a width share and
colour. A legend under it lists every non-zero bucket with its size and
share. No chart library.
