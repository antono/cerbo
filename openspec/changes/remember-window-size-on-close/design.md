## Context

`window::save_size(&app)` already reads `inner_size`, `scale_factor`,
`is_maximized` and `is_minimized`, converts to logical `WindowBounds`, and
merges them into `ui.toml`; it is called from the `app_exit` Tauri command.
The main window is frameless; the window manager can still request its close
directly (`Alt+F4`, a desktop shortcut, or a session logout), which Tauri
delivers as `WindowEvent::CloseRequested` and, if JS has no close listener,
destroys the window without running `app_exit`.

## Decisions

### D1: Save on the native close request

`run_with_link` registers `Builder::on_window_event`; on
`tauri::WindowEvent::CloseRequested` for the main window it calls
`window::save_size_for(window)` before the close proceeds. The callback is
synchronous and does a small atomic file write; failures are logged with the
same warning as `app_exit` and never block closing. The JS
`onCloseRequested` listener in `PageEditor.svelte` only flushes the editor;
it is unaffected.

### D2: One shared implementation

`window.rs` keeps `save_size(&AppHandle)` for `app_exit` and adds
`save_size_for(&tauri::Window)` for the native event. Both extract the same
window properties through a tiny internal trait implemented for
`tauri::Window` and `tauri::WebviewWindow`, then call a shared
`store_bounds(&AppHandle, WindowBounds)` that loads/merges/saves `ui.toml`.
The existing `savable` rules (minimum size, scale, not maximized/minimized)
stay in one place.

### D3: Tests

Unit tests cover the existing pure bounds rules. An e2e spec resizes the
window, closes it the way the window manager does, and asserts that `ui.toml`
holds the new logical bounds; starting the app again opens it at that size.
No new configuration keys or protocol changes are needed.

## Risks / Trade-offs

- A close that happens before the window's first layout reports the default
  size; it is ignored by the existing minimum-size check.
- On exit through `app_exit`, the size is saved twice (once explicitly, once
  by the close event if the runtime emits one); the second write is
  idempotent.
