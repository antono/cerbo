# Proposal

## Why

The desktop app draws its UI in a system webview, which brings most of its install size and a second language to the codebase. The toolkit research (`docs/archive/2026-12-30-ui-toolkit-research.md`) recommends trying a native GPU-rendered UI on Rune, and names the Markdown editor with live preview as the main risk. This change tests that risk with a small app that people can run beside the current one.

## What Changes

- Add `cerbruno`, a second desktop app in its own top-level directory, with its own Cargo workspace and lock file. It draws natively, with no webview and no HTML.
- `cerbruno` opens a vault, shows its object tree, and opens and edits Markdown pages with live preview.
- It saves through the same core library as the other clients, and never overwrites a page that changed on disk.
- It can render a view to a PNG without a display, for tests.
- `cerbo-desktop` keeps its code, its behaviour and its place as the main app.

### Non-goals

- Replacing or removing `cerbo-desktop`, or matching all its features.
- The agent panel, git, search, databases, canvases, attachments and settings.
- HTML viewers for custom object types. They get their own change once the editor is proven.
- Android, macOS and Windows builds.
- Packaging in the flake or a release.

## Capabilities

### New Capabilities

- `native-desktop-ui`: the native desktop app `cerbruno`: opening a vault, the object tree, editing pages with live preview, safe saving, and living beside `cerbo-desktop`.

### Modified Capabilities

None.

## Impact

- New directory `cerbruno/`. The main workspace, its `Cargo.lock` and the Nix packages do not change.
- `devenv.nix` gets one variable, the path of the libraries Rune loads at run time.
- New dependency: Rune (MIT), pre-release, pinned to one git revision.
- `core` is used as it is. `src/`, `src-tauri/`, `cerboid/` and `cli/` are not touched.
