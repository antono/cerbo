## Why

The window size is currently written to `ui.toml` only by `app_exit`, the
handler of the in-app close button and `Ctrl+Q` (spec
`application-lifecycle`, "Secure Application Exit"). Closing the window from
the window manager (`Alt+F4`, the desktop's close action) requests the native
close event and destroys the window without going through `app_exit`, so the
size at that close is never saved and the next start opens at the previous
size (or the default).

## What Changes

- The desktop app saves the main window's current size when the native
  window-close request arrives, before the window is destroyed, through a
  shared helper with `app_exit`.
- The saved bounds stay in logical pixels, ignore maximized and minimized
  windows, reject broken or too-small sizes, and merge into the existing
  `ui.toml` settings without touching other fields.
- The next start restores that size as it already does for `app_exit`.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `application-lifecycle`: closing the window from the window manager saves
  the window size before the window is destroyed.

## Non-goals

- Remembering the window position, monitor or maximized state.
- Changing how `ui.toml` is structured or how the window is restored.
- Saving on every resize event (no disk writes while the person drags an
  edge).

## Impact

- `src-tauri/src/window.rs`: shared save helper and close-request handling.
- `src-tauri/src/lib.rs`: register the window close handler.
- `e2e/specs/vault/window-size.e2e.ts`: resize, close like the window
  manager, and check the saved bounds and restored size.
