## 1. Desktop

- [x] 1.1 `src-tauri/src/window.rs`: shared bounds extraction for `Window` and `WebviewWindow`, `save_size_for` on a native window, shared `store_bounds`; keep existing `app_exit` behavior
- [x] 1.2 `src-tauri/src/lib.rs`: save the main window's size on `WindowEvent::CloseRequested` (log a warning on failure), leaving other window events untouched
- [x] 1.3 Unit tests for the bounds rules remain green; add one for a broken scale/zero size if not covered

## 2. Verification

- [x] 2.1 e2e `window-size` (desktop): resize the window, close it natively (CloseRequested, the window manager's Alt+F4), verify `ui.toml` has the new `windowBounds`; the next session starts at the bounds from that same `ui.toml`
- [x] 2.2 Run `cargo test -p cerbo-desktop --lib`, `bun run check`, and the targeted e2e specs (`window-size`, `right-panel-tabs`)

## 3. Release

- [x] 3.1 Update version-bearing files via `python3 scripts/version.py set <next>`, commit, push and release as requested (`v0.2.20` published)
