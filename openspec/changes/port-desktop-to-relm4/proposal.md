# Port the desktop to relm4

## Why

The desktop runs its interface in a webview. WebKitGTK is about 834 MiB of the
1,183 MiB install, and every view goes through HTML. A GTK 4 interface in Rust
drops the web engine, looks native on Linux and calls `cerbo-core` directly.
The spike (`spike.md`) showed that the risky parts work: a live-preview editor
(13 ms per key at 200 KB), diagrams, PDF, a node canvas, a large grid and
end-to-end tests with real input.

## What Changes

- A new binary `cerbo-gtk`, built with relm4 and libadwaita, in `desktop/`.
- The desktop's own logic, now in `src-tauri/src` and TypeScript, is ported to
  `desktop/services` (no GTK) and to pure Rust modules beside the widgets.
- The interface follows the GNOME HIG and uses libadwaita widgets (`hig.md`),
  so it looks different from the web version while doing the same.
- A new e2e suite in Rust drives the real binary with real keys and pointer.
- Nix packages and the development shell gain the GTK 4 build.
- At least 90% of today's desktop functions, weighted, as counted by
  `parity.py` over the 1,104 features in `inventory/`.

## Capabilities

### New Capabilities

- `native-gtk-desktop`: the GTK desktop, its parity with the current one, its
  start, its storage and its tests.

### Modified Capabilities

None. The existing desktop specs describe behaviour, and the new app follows
them. Where a spec and today's code differ, the new app follows the code; the
inventory lists each case. In looks it follows the GNOME HIG.

## Impact

- New: `desktop/*` crates, `nix` packages, dependencies in `Cargo.lock`.
- `core`, `cerboid`, `cli` keep their behaviour.
- `src-tauri` and `src/` stay as they are.

## Non-goals

- Android and iOS. The Tauri app stays for the phone.
- Removing the Tauri desktop. That is a later decision, after daily use.
- macOS and Windows builds of the new app.
- Looking the same as the web version.
- Changing what features do. Known bugs found on the way are listed, and fixed
  only when copying them would be more work.
- The widget showcase (`catalog/`).
