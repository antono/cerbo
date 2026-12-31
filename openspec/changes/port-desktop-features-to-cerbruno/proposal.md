# Proposal

## Why

`cerbruno` showed that a native UI on Rune can carry Cerbo's editor, but it only shows a tree and edits pages. To judge whether it can replace the webview app, people must be able to do their daily work in it: search, links, databases, canvases, the agent, git and vault management.

## What Changes

- `cerbruno` gets the features of `cerbo-desktop` on Linux. The behaviour is the one the existing specs describe; 459 entries in `parity/` list it, and 447 of them are planned.
- Pages open in a new reading mode. The editor gets tables, pictures, task boxes, link pickers and attachments, and stays fast on long pages.
- `[Text](cerbo:///<uuid>)` is the only internal link. `[[Title]]` and `![[file]]` are plain text.
- Databases, canvases, ontologies and pictures open in the window instead of a "cannot be shown yet" notice.
- `cerbruno` starts or joins the same daemon as the other clients, for the agent, git and temporary objects.
- A few behaviours differ on purpose, either because Rune cannot do them or because the old app does something harmful. Each is a requirement of its own.
- An automatic test run reports how many parity entries are covered. `coverage.md` lists the test for each scenario of the spec.

### Non-goals

- Replacing, changing or removing `cerbo-desktop`. It stays the main app and opens `cerbo:` links of other programs; `cerbruno` opens one that is given to it at start.
- The drawn schema of an ontology, showing PDF files in the window, and rendering raw HTML.
- Android, macOS, Windows and phone layouts.
- Packaging in the flake or a release.
- Changes to `core`, `cerboid`, `cli`, the vault format or the daemon protocol.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `native-desktop-ui`: from a tree and an editor to the features of the desktop app. It names, per area, the existing specs that bind `cerbruno`, and states the deliberate differences.

The named specs themselves do not change, because they still bind `cerbo-desktop`.

## Impact

- `cerbruno/` becomes a workspace of twelve crates, with new dependencies for file watching, notifications and HTTP.
- `devenv.nix` gets `cargo-nextest` and a software Vulkan driver, for the tests.
- `cerbruno/` copies some logic of `src-tauri/`, so a fix there may be needed twice while both apps live.
- Some of the named specs are still in active changes (among them `replace-carta-editor`, `unify-window-toolbar`, `temporary-objects`, `add-canvas-object`). They should be archived before this change.
